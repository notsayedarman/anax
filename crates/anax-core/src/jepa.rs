//! Rust JEPA encoder (D10): ViT-S/16 forward pass over the LeJEPA GGUF.
//!
//! Architecture comes from the file's own metadata: 384 embed, 12 layers,
//! 6 heads, ffn 1536, patch 16, 224 image, fused QKV, GELU-erf, LN eps 1e-6,
//! learned positions, CLS token. Tensor layout is ggml's: dim0 is the
//! fastest-varying (input) axis, so a linear weight is [in, out] stored as
//! `out` contiguous rows of `in` values.
//!
//! GELU uses the erf approximation of Abramowitz-Stegun 7.1.26 (max error
//! 1.5e-7), documented rather than hidden.

use crate::gguf::{Gguf, GgufError};

#[derive(Debug, Clone, PartialEq)]
pub struct JepaConfig {
    pub embed: usize,
    pub heads: usize,
    pub layers: usize,
    pub ffn: usize,
    pub patch: usize,
    pub img: usize,
    pub ln_eps: f32,
}

#[derive(Debug, Clone)]
struct Block {
    ln1_w: Vec<f32>,
    ln1_b: Vec<f32>,
    qkv_w: Vec<f32>,
    qkv_b: Vec<f32>,
    out_w: Vec<f32>,
    out_b: Vec<f32>,
    ln2_w: Vec<f32>,
    ln2_b: Vec<f32>,
    up_w: Vec<f32>,
    up_b: Vec<f32>,
    down_w: Vec<f32>,
    down_b: Vec<f32>,
}

/// A loaded ViT encoder.
#[derive(Debug, Clone)]
pub struct JepaEncoder {
    pub cfg: JepaConfig,
    patch_w: Vec<f32>,
    patch_b: Vec<f32>,
    cls: Vec<f32>,
    pos: Vec<f32>,
    blocks: Vec<Block>,
    norm_w: Vec<f32>,
    norm_b: Vec<f32>,
}

fn erf(x: f32) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0
        - (((((1.0614054 * t - 1.4531521) * t) + 1.4214138) * t - 0.28449672) * t + 0.2548296)
            * t
            * (-x * x).exp();
    sign * y
}

fn gelu_erf(x: f32) -> f32 {
    0.5 * x * (1.0 + erf(x / std::f32::consts::SQRT_2))
}

fn layernorm(x: &[f32], w: &[f32], b: &[f32], eps: f32) -> Vec<f32> {
    let n = x.len() as f32;
    let mean = x.iter().sum::<f32>() / n;
    let var = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
    let inv = 1.0 / (var + eps).sqrt();
    x.iter()
        .enumerate()
        .map(|(i, v)| (v - mean) * inv * w[i] + b[i])
        .collect()
}

/// y = W x + b with W stored as [out][in] rows (ggml [in, out]).
fn linear(x: &[f32], w: &[f32], b: &[f32], out: usize) -> Vec<f32> {
    let input = x.len();
    debug_assert_eq!(w.len(), input * out);
    let mut y = vec![0.0f32; out];
    for (j, yj) in y.iter_mut().enumerate() {
        let row = &w[j * input..(j + 1) * input];
        let mut s = b[j];
        for i in 0..input {
            s += x[i] * row[i];
        }
        *yj = s;
    }
    y
}

fn softmax(x: &mut [f32]) {
    let max = x.iter().fold(f32::NEG_INFINITY, |m, v| m.max(*v));
    let mut sum = 0.0;
    for v in x.iter_mut() {
        *v = (*v - max).exp();
        sum += *v;
    }
    for v in x.iter_mut() {
        *v /= sum;
    }
}

/// Multi-head attention over token rows (extracted from
/// `JepaEncoder::attention` so equivalence tests can call it without a
/// loaded GGUF). `qkv[j]` is token j's fused [Q|K|V] row of length 3*embed.
fn attention_heads(embed: usize, heads: usize, x: &[Vec<f32>], qkv: &[Vec<f32>]) -> Vec<Vec<f32>> {
    let (e, h) = (embed, heads);
    let hd = e / h;
    let scale = 1.0 / (hd as f32).sqrt();
    let mut out = vec![vec![0.0f32; e]; x.len()];
    for head in 0..h {
        let off = head * hd;
        let mut scores = vec![0.0f32; x.len()];
        for (i, o) in out.iter_mut().enumerate() {
            for (j, kv) in qkv.iter().enumerate() {
                let mut s = 0.0;
                for d in 0..hd {
                    s += qkv[i][off + d] * kv[e + off + d];
                }
                scores[j] = s * scale;
            }
            softmax(&mut scores);
            for d in 0..hd {
                let mut acc = 0.0;
                for (j, kv) in qkv.iter().enumerate() {
                    acc += scores[j] * kv[2 * e + off + d];
                }
                o[off + d] = acc;
            }
        }
    }
    out
}

impl JepaEncoder {
    pub fn from_gguf(g: &Gguf) -> Result<Self, GgufError> {
        let u32m = |k: &str| {
            g.metadata
                .get(k)
                .and_then(|v| v.as_u32())
                .ok_or_else(|| GgufError::UnknownTensor(k.into()))
                as Result<u32, GgufError>
        };
        let cfg = JepaConfig {
            embed: u32m("jepa.enc.embed_dim")? as usize,
            heads: u32m("jepa.enc.n_head")? as usize,
            layers: u32m("jepa.enc.n_layer")? as usize,
            ffn: u32m("jepa.enc.ffn_dim")? as usize,
            patch: u32m("jepa.enc.patch_size")? as usize,
            img: u32m("jepa.enc.img_size")? as usize,
            ln_eps: g
                .metadata
                .get("jepa.enc.ln_eps")
                .and_then(|v| v.as_f32())
                .unwrap_or(1e-6),
        };
        let patch_w = g.tensor_f32("enc.patch_embed.weight")?;
        let patch_b = g.tensor_f32("enc.patch_embed.bias")?;
        let cls = g.tensor_f32("enc.cls_token")?;
        let pos = g.tensor_f32("enc.pos_embed")?;
        let norm_w = g.tensor_f32("enc.norm.weight")?;
        let norm_b = g.tensor_f32("enc.norm.bias")?;
        let mut blocks = Vec::with_capacity(cfg.layers);
        for i in 0..cfg.layers {
            let p = |s: &str| format!("enc.blk.{i}.{s}");
            blocks.push(Block {
                ln1_w: g.tensor_f32(&p("ln1.weight"))?,
                ln1_b: g.tensor_f32(&p("ln1.bias"))?,
                qkv_w: g.tensor_f32(&p("attn_qkv.weight"))?,
                qkv_b: g.tensor_f32(&p("attn_qkv.bias"))?,
                out_w: g.tensor_f32(&p("attn_out.weight"))?,
                out_b: g.tensor_f32(&p("attn_out.bias"))?,
                ln2_w: g.tensor_f32(&p("ln2.weight"))?,
                ln2_b: g.tensor_f32(&p("ln2.bias"))?,
                up_w: g.tensor_f32(&p("ffn_up.weight"))?,
                up_b: g.tensor_f32(&p("ffn_up.bias"))?,
                down_w: g.tensor_f32(&p("ffn_down.weight"))?,
                down_b: g.tensor_f32(&p("ffn_down.bias"))?,
            });
        }
        Ok(JepaEncoder {
            cfg,
            patch_w,
            patch_b,
            cls,
            pos,
            blocks,
            norm_w,
            norm_b,
        })
    }

    fn patch_tokens(&self, image: &[f32]) -> Vec<Vec<f32>> {
        let (e, p, s) = (self.cfg.embed, self.cfg.patch, self.cfg.img);
        let grid = s / p;
        let mut tokens = Vec::with_capacity(grid * grid + 1);
        tokens.push(self.cls.clone());
        for ph in 0..grid {
            for pw in 0..grid {
                let mut t = self.patch_b.clone();
                for c in 0..3 {
                    for kh in 0..p {
                        for kw in 0..p {
                            let px = image[c * s * s + (ph * p + kh) * s + pw * p + kw];
                            if px == 0.0 {
                                continue;
                            }
                            let base = c * p * p + kh * p + kw;
                            for o in 0..e {
                                t[o] += px * self.patch_w[o * 3 * p * p + base];
                            }
                        }
                    }
                }
                tokens.push(t);
            }
        }
        for (j, t) in tokens.iter_mut().enumerate() {
            for d in 0..e {
                t[d] += self.pos[d + j * e];
            }
        }
        tokens
    }

    fn attention(&self, x: &[Vec<f32>], qkv: &[Vec<f32>]) -> Vec<Vec<f32>> {
        attention_heads(self.cfg.embed, self.cfg.heads, x, qkv)
    }

    /// Encode one image: `3*img*img` values, already normalized and cropped.
    /// Returns the final-norm CLS vector of `embed` values.
    pub fn forward(&self, image: &[f32]) -> Vec<f32> {
        assert_eq!(
            image.len(),
            3 * self.cfg.img * self.cfg.img,
            "image must be 3*H*W"
        );
        let eps = self.cfg.ln_eps;
        let e = self.cfg.embed;
        let mut tokens = self.patch_tokens(image);
        for blk in &self.blocks {
            // attention sub-block
            let normed: Vec<Vec<f32>> = tokens
                .iter()
                .map(|t| layernorm(t, &blk.ln1_w, &blk.ln1_b, eps))
                .collect();
            let qkv: Vec<Vec<f32>> = normed
                .iter()
                .map(|t| linear(t, &blk.qkv_w, &blk.qkv_b, 3 * e))
                .collect();
            let attn = self.attention(&normed, &qkv);
            for (t, a) in tokens.iter_mut().zip(attn) {
                let proj = linear(&a, &blk.out_w, &blk.out_b, e);
                for d in 0..e {
                    t[d] += proj[d];
                }
            }
            // MLP sub-block
            for t in tokens.iter_mut() {
                let normed = layernorm(t, &blk.ln2_w, &blk.ln2_b, eps);
                let up = linear(&normed, &blk.up_w, &blk.up_b, self.cfg.ffn);
                let act: Vec<f32> = up.into_iter().map(gelu_erf).collect();
                let down = linear(&act, &blk.down_w, &blk.down_b, e);
                for d in 0..e {
                    t[d] += down[d];
                }
            }
        }
        layernorm(&tokens[0], &self.norm_w, &self.norm_b, eps)
    }
}

/// JEPA vision grounding (idea #12): turn labeled images into induction rows
/// by embedding each image with `embed` (in production
/// `JepaEncoder::forward`) and taking the first `dims` embedding components
/// as numeric inputs. Induction then runs over grounded descriptors instead
/// of pixels; `dims` < embedding width keeps induced arities feasible.
pub fn grounded_examples<F>(
    images: &[(Vec<f32>, f64)],
    embed: F,
    dims: usize,
) -> Vec<crate::assimilate::Example>
where
    F: Fn(&[f32]) -> Vec<f32>,
{
    images
        .iter()
        .map(|(img, label)| {
            let emb = embed(img);
            crate::assimilate::Example {
                inputs: emb.iter().take(dims).map(|v| *v as f64).collect(),
                output: *label,
            }
        })
        .collect()
}

/// JEPA vision grounding with a loaded encoder (idea #12, full form):
/// embed each labeled raw image (`3*img*img` f32 values) with the real
/// `JepaEncoder` and keep the first `dims` embedding components as inputs.
pub fn grounded_rows(
    images: &[(Vec<f32>, f64)],
    enc: &JepaEncoder,
    dims: usize,
) -> Vec<crate::assimilate::Example> {
    grounded_examples(images, |px| enc.forward(px), dims)
}

/// GELU(erf) expressed in the induced language (idea #19, bootstrap slice):
/// the same Abramowitz–Stegun erf approximation as the hand-written `erf`
/// above, built as an `Expr` tree over v0. `exp` is `pow(e, ·)`; the sign
/// is `sel(u, u/|u|, 0)` (idea #19 `Select`), so gelu(0) = 0 exactly.
/// Runtime pure-math kernels, written and executed in the induced
/// language itself.
pub fn gelu_expr() -> crate::assimilate::Expr {
    gelu_of(crate::assimilate::Expr::Var(0))
}

/// GELU(erf) applied to an arbitrary subexpression (idea #19 composition):
/// the `gelu_expr` tree with its input slot replaced by `input`, so kernels
/// can apply GELU to a computed pre-activation inside a fold step.
pub fn gelu_of(input: crate::assimilate::Expr) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let c = Expr::Const;
    let v0 = input;
    let u = Expr::Div(
        Box::new(v0.clone()),
        Box::new(c(std::f64::consts::SQRT_2)),
    );
    let absu = Expr::Abs(Box::new(u.clone()));
    let t = Expr::Div(
        Box::new(c(1.0)),
        Box::new(Expr::Add(
            Box::new(c(1.0)),
            Box::new(Expr::Mul(Box::new(c(0.3275911)), Box::new(absu.clone()))),
        )),
    );
    // Horner polynomial in t, coefficients exactly as in `erf` above.
    let step = |acc: Expr, coef: f64, sub: bool| {
        let m = Expr::Mul(Box::new(acc), Box::new(t.clone()));
        if sub {
            Expr::Sub(Box::new(m), Box::new(c(coef)))
        } else {
            Expr::Add(Box::new(m), Box::new(c(coef)))
        }
    };
    let mut y = Expr::Sub(
        Box::new(Expr::Mul(Box::new(c(1.0614054)), Box::new(t.clone()))),
        Box::new(c(1.4531521)),
    );
    y = step(y, 1.4214138, false);
    y = step(y, 0.28449672, true);
    y = step(y, 0.2548296, false);
    let exp_term = Expr::Pow(
        Box::new(c(std::f64::consts::E)),
        Box::new(Expr::Neg(Box::new(Expr::Mul(
            Box::new(u.clone()),
            Box::new(u.clone()),
        )))),
    );
    let y = Expr::Mul(
        Box::new(Expr::Mul(Box::new(y), Box::new(t))),
        Box::new(exp_term),
    );
    let erf_abs = Expr::Sub(Box::new(c(1.0)), Box::new(y));
    let sign = Expr::Select(
        Box::new(u.clone()),
        Box::new(Expr::Div(Box::new(u), Box::new(absu))),
        Box::new(c(0.0)),
    );
    let erf = Expr::Mul(Box::new(sign), Box::new(erf_abs));
    Expr::Mul(
        Box::new(c(0.5)),
        Box::new(Expr::Mul(
            Box::new(v0),
            Box::new(Expr::Add(Box::new(c(1.0)), Box::new(erf))),
        )),
    )
}

/// One layernorm element in the induced language (idea #19 bootstrap
/// slice): inputs `(x, mean, var, w, b)` → `(x-mean)/sqrt(var+eps)*w + b`,
/// with eps = 1e-6 and sqrt as `pow(·, 0.5)`. Aggregation (mean/var over
/// the vector) stays with the host loop, as in the hand-written kernel.
pub fn layernorm_elem_expr() -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let v = |i: usize| Box::new(Expr::Var(i));
    Expr::Add(
        Box::new(Expr::Mul(
            Box::new(Expr::Div(
                Box::new(Expr::Sub(v(0), v(1))),
                Box::new(Expr::Pow(
                    Box::new(Expr::Add(v(2), Box::new(Expr::Const(1e-6)))),
                    Box::new(Expr::Const(0.5)),
                )),
            )),
            v(3),
        )),
        v(4),
    )
}

/// One MLP (FFN) output element in the induced language (idea #19):
/// `out[j] = Σ_k gelu(Σ_d x[d]·W1[k,d] + b1[k]) · W2[j,k] + b2[j]`.
/// Layout: `[x (embed), W1 (ffn×embed row-major), b1 (ffn),
/// W2 (embed×ffn row-major), b2 (embed)]`. Outer bounded fold over the
/// hidden units k; inner bounded fold over d for each pre-activation
/// (both read operands by dynamic `Index` in their shifted scopes);
/// GELU via `gelu_of`. Mirrors hand `linear` + `gelu_erf` composition.
pub fn ffn_elem_expr(embed: usize, ffn: usize, j: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let c = Expr::Const;
    let idx = |base: f64, var: usize| {
        Expr::Index(Box::new(Expr::Add(
            Box::new(c(base)),
            Box::new(Expr::Var(var)),
        )))
    };
    // Inner dot over d, in the OUTER fold's step scope: x_d at inner-scope
    // 6+d (elem is unused; reads are by Index), W1[k,d] at inner-scope
    // 6 + embed + k*embed + d with k at inner-scope Var(5).
    let inner_dot = Expr::Fold {
        count: embed,
        init: Box::new(c(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(
                Box::new(idx(6.0, 2)),
                Box::new(Expr::Index(Box::new(Expr::Add(
                    Box::new(Expr::Add(
                        Box::new(c((6 + embed) as f64)),
                        Box::new(Expr::Mul(
                            Box::new(c(embed as f64)),
                            Box::new(Expr::Var(5)),
                        )),
                    )),
                    Box::new(Expr::Var(2)),
                )))),
            )),
        )),
    };
    // b1[k] in outer step scope: outer index embed + ffn*embed + k.
    let b1k = idx((3 + embed + ffn * embed) as f64, 2);
    let hidden = gelu_of(Expr::Add(Box::new(inner_dot), Box::new(b1k)));
    // W2[j,k]: outer index embed + ffn*embed + ffn + j*ffn + k.
    let w2jk = idx((3 + embed + ffn * embed + ffn + j * ffn) as f64, 2);
    Expr::Fold {
        count: ffn,
        init: Box::new(Expr::Var(embed + ffn * embed + ffn + embed * ffn + j)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(hidden), Box::new(w2jk))),
        )),
    }
}

/// One linear-layer output element in the induced language (idea #19):
/// arity 2n+1 — x (n), one weight row w (n), bias b. Bounded fold over d
/// reading w at step-scope index 3+n+d; init is the bias. Mirrors one
/// output of hand `linear` (used for QKV/FFN projections in composition).
pub fn linear_elem_expr(n: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::Fold {
        count: n,
        init: Box::new(Expr::Var(2 * n)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(
                Box::new(Expr::Var(1)),
                Box::new(Expr::Index(Box::new(Expr::Add(
                    Box::new(Expr::Const((3 + n) as f64)),
                    Box::new(Expr::Var(2)),
                )))),
            )),
        )),
    }
}

/// Softmax max pass in the induced language (idea #19 iteration): arity n,
/// bounded `Fold` computing max over inputs. First pass of hand `softmax`.
pub fn softmax_max_expr(n: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::Fold {
        count: n,
        init: Box::new(Expr::Var(0)),
        step: Box::new(Expr::Max(Box::new(Expr::Var(0)), Box::new(Expr::Var(1)))),
    }
}

/// Softmax denominator pass in the induced language (idea #19): arity n+1
/// (x0..x(n-1), m) computing Σ exp(x_i − m) by bounded fold. In step scope
/// m sits at index 3+n (after acc, elem, and idx).
pub fn softmax_sum_expr(n: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::Fold {
        count: n,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Pow(
                Box::new(Expr::Const(std::f64::consts::E)),
                Box::new(Expr::Sub(
                    Box::new(Expr::Var(1)),
                    Box::new(Expr::Var(3 + n)),
                )),
            )),
        )),
    }
}

/// One softmax element in the induced language (idea #19): arity n+3
/// (x0..x(n-1), idx, m, s) computing exp(pick(x, idx) − m) / s, where the
/// pick is a nested `Select` chain on (idx − i). Composing max + sum +
/// element reproduces hand `softmax` element-for-element.
pub fn softmax_elem_expr(n: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let mut pick = Expr::Var(n - 1);
    for i in (0..n - 1).rev() {
        pick = Expr::Select(
            Box::new(Expr::Sub(
                Box::new(Expr::Var(n)),
                Box::new(Expr::Const(i as f64)),
            )),
            Box::new(pick),
            Box::new(Expr::Var(i)),
        );
    }
    Expr::Div(
        Box::new(Expr::Pow(
            Box::new(Expr::Const(std::f64::consts::E)),
            Box::new(Expr::Sub(Box::new(pick), Box::new(Expr::Var(n + 1)))),
        )),
        Box::new(Expr::Var(n + 2)),
    )
}

/// Attention accumulation over a runtime-length token sequence in the
/// induced language (idea #19 variable-length): inputs are scores
/// followed by `count_var` = token count T; the `FoldDyn` sums
/// exp(score_i) over the first T scores — the denominator accumulation of
/// a hand attention loop whose length is known only at runtime.
pub fn attention_denom_expr(count_var: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::FoldDyn {
        count_var,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Pow(
                Box::new(Expr::Const(std::f64::consts::E)),
                Box::new(Expr::Var(1)),
            )),
        )),
    }
}

/// Attention score for one token in the induced language (idea #19):
/// arity 2*hd+1 — q (hd), k_j (hd), scale. The dot product is a bounded
/// fold whose step reads k at scope index `3 + hd + idx` (`Index` over the
/// step scope [acc, elem, idx, outer...]).
pub fn attention_score_expr(hd: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let dot = Expr::Fold {
        count: hd,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(
                Box::new(Expr::Var(1)),
                Box::new(Expr::Index(Box::new(Expr::Add(
                    Box::new(Expr::Const((3 + hd) as f64)),
                    Box::new(Expr::Var(2)),
                )))),
            )),
        )),
    };
    Expr::Mul(Box::new(dot), Box::new(Expr::Var(2 * hd)))
}

/// Softmax weight of token j in the induced language (idea #19):
/// arity max_tokens+3 — scores buffer, T (runtime token count), j, m
/// (max score). Denominator by `FoldDyn` over the first T scores; the
/// picked score s_j by dynamic `Index`.
pub fn attention_weight_expr(max_tokens: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    // Step scope: v0=acc, v1=elem, v2=idx, outer shifted by 3; m is outer
    // index max_tokens+2, hence scope index max_tokens+5.
    let denom = Expr::FoldDyn {
        count_var: max_tokens,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Pow(
                Box::new(Expr::Const(std::f64::consts::E)),
                Box::new(Expr::Sub(
                    Box::new(Expr::Var(1)),
                    Box::new(Expr::Var(max_tokens + 5)),
                )),
            )),
        )),
    };
    let pick = Expr::Index(Box::new(Expr::Var(max_tokens + 1)));
    Expr::Div(
        Box::new(Expr::Pow(
            Box::new(Expr::Const(std::f64::consts::E)),
            Box::new(Expr::Sub(
                Box::new(pick),
                Box::new(Expr::Var(max_tokens + 2)),
            )),
        )),
        Box::new(denom),
    )
}

/// Attention weighted-sum output element in the induced language
/// (idea #19): arity max_tokens + max_tokens*hd + 1 — weights block,
/// V block (tokens × hd), T last. `FoldDyn` accumulates
/// Σ_{j<T} w_j · V_j[d] with both factors read by dynamic `Index`.
/// Composing score + weight + out reproduces hand `attention` per head.
pub fn attention_out_expr(
    hd: usize,
    d: usize,
    max_tokens: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::FoldDyn {
        count_var: max_tokens + max_tokens * hd,
        init: Box::new(Expr::Const(0.0)),
        // Step scope shifts outer inputs by 3: w_j at 3+j, V_j[d] at
        // 3 + max_tokens + j*hd + d.
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(
                Box::new(Expr::Index(Box::new(Expr::Add(
                    Box::new(Expr::Const(3.0)),
                    Box::new(Expr::Var(2)),
                )))),
                Box::new(Expr::Index(Box::new(Expr::Add(
                    Box::new(Expr::Const((3 + max_tokens + d) as f64)),
                    Box::new(Expr::Mul(
                        Box::new(Expr::Const(hd as f64)),
                        Box::new(Expr::Var(2)),
                    )),
                )))),
            )),
        )),
    }
}

fn add_const(e: crate::assimilate::Expr, c: f64) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::Add(Box::new(e), Box::new(Expr::Const(c)))
}

/// Unrolled dot product Σ_d Index(q_base+d) * Index(k_base+d) in the induced
/// language (hd >= 1). `q_base`/`k_base` are index expressions in the
/// current scope; no inner fold needed, so scope shifts stay flat.
fn dot_unrolled(
    hd: usize,
    q_base: crate::assimilate::Expr,
    k_base: crate::assimilate::Expr,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let mut sum = Expr::Mul(
        Box::new(Expr::Index(Box::new(q_base.clone()))),
        Box::new(Expr::Index(Box::new(k_base.clone()))),
    );
    for dd in 1..hd {
        let term = Expr::Mul(
            Box::new(Expr::Index(Box::new(add_const(q_base.clone(), dd as f64)))),
            Box::new(Expr::Index(Box::new(add_const(k_base.clone(), dd as f64)))),
        );
        sum = Expr::Add(Box::new(sum), Box::new(term));
    }
    sum
}

/// Score of token j (step-scope Var(2)) for the query/head derived from g
/// (step-scope Var(5)), in the token-fold step scope
/// `[acc, elem, j, T, i, g, tokens...]`. Shared by the max/denominator/
/// numerator passes of `attention_full_out_expr`.
fn token_score_in_step(hd: usize, embed: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let head = Expr::Floor(Box::new(Expr::Div(
        Box::new(Expr::Var(5)),
        Box::new(Expr::Const(hd as f64)),
    )));
    let q_base = Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Const(6.0)),
            Box::new(Expr::Mul(
                Box::new(Expr::Const((3 * embed) as f64)),
                Box::new(Expr::Var(4)),
            )),
        )),
        Box::new(Expr::Mul(
            Box::new(head.clone()),
            Box::new(Expr::Const(hd as f64)),
        )),
    );
    let k_base = Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Const((6 + embed) as f64)),
            Box::new(Expr::Mul(
                Box::new(Expr::Const((3 * embed) as f64)),
                Box::new(Expr::Var(2)),
            )),
        )),
        Box::new(Expr::Mul(Box::new(head), Box::new(Expr::Const(hd as f64)))),
    );
    Expr::Mul(
        Box::new(Expr::Const(1.0 / (hd as f64).sqrt())),
        Box::new(dot_unrolled(hd, q_base, k_base)),
    )
}

/// Max-score pass for the full attention kernel (idea #19 composition):
/// inputs `[T, i, g, token blocks...]`; FoldDyn over runtime T tokens of
/// the per-token score for g's head. Output feeds the m slot below.
pub fn attention_max_expr(embed: usize, heads: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let head0 = Expr::Floor(Box::new(Expr::Div(
        Box::new(Expr::Var(2)),
        Box::new(Expr::Const(hd as f64)),
    )));
    let q_base0 = Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Const(3.0)),
            Box::new(Expr::Mul(
                Box::new(Expr::Const((3 * embed) as f64)),
                Box::new(Expr::Var(1)),
            )),
        )),
        Box::new(Expr::Mul(
            Box::new(head0.clone()),
            Box::new(Expr::Const(hd as f64)),
        )),
    );
    let k_base0 = Expr::Add(
        Box::new(Expr::Const((3 + embed) as f64)),
        Box::new(Expr::Mul(Box::new(head0), Box::new(Expr::Const(hd as f64)))),
    );
    let first = Expr::Mul(
        Box::new(Expr::Const(1.0 / (hd as f64).sqrt())),
        Box::new(dot_unrolled(hd, q_base0, k_base0)),
    );
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(first),
        step: Box::new(Expr::Max(
            Box::new(Expr::Var(0)),
            Box::new(token_score_in_step(hd, embed)),
        )),
    }
}

/// Full multi-head attention output element in the induced language
/// (idea #19 composition): one `Expr` computing
/// `out[i][g] = Σ_j softmax_j(score) · V_j[g]` for runtime token count T
/// and runtime query/dim (i, g), head derived in-language as floor(g/hd).
/// Layout: `[T, i, g, token blocks (max_tokens × 3*embed, padded), m]`
/// where m is `attention_max_expr`'s output for this (i, g). Two FoldDyn
/// passes (denominator, numerator) reuse the unrolled score kernel.
pub fn attention_full_out_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let m_step = Expr::Var(6 + 3 * max_tokens * embed);
    let exp_term = |m: &Expr| {
        Expr::Pow(
            Box::new(Expr::Const(std::f64::consts::E)),
            Box::new(Expr::Sub(
                Box::new(token_score_in_step(hd, embed)),
                Box::new(m.clone()),
            )),
        )
    };
    let denom = Expr::FoldDyn {
        count_var: 0,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(Box::new(Expr::Var(0)), Box::new(exp_term(&m_step)))),
    };
    let v_read = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Const((6 + 2 * embed) as f64)),
            Box::new(Expr::Mul(
                Box::new(Expr::Const((3 * embed) as f64)),
                Box::new(Expr::Var(2)),
            )),
        )),
        Box::new(Expr::Var(5)),
    )));
    let numer = Expr::FoldDyn {
        count_var: 0,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(exp_term(&m_step)), Box::new(v_read))),
        )),
    };
    Expr::Div(Box::new(numer), Box::new(denom))
}

/// Layernorm mean aggregation in the induced language (idea #19): arity n,
/// bounded fold summing inputs, divided by n. First half of hand
/// `layernorm` (host still feeds the vector element by element).
pub fn layernorm_mean_expr(n: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let sum = Expr::Fold {
        count: n,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Var(1)),
        )),
    };
    Expr::Div(Box::new(sum), Box::new(Expr::Const(n as f64)))
}

/// Layernorm variance aggregation in the induced language (idea #19):
/// arity n+1 — x (n) followed by mean; bounded fold of squared deviations
/// (in step scope the mean sits at index 3+n), divided by n.
pub fn layernorm_var_expr(n: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let sum = Expr::Fold {
        count: n,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Pow(
                Box::new(Expr::Sub(
                    Box::new(Expr::Var(1)),
                    Box::new(Expr::Var(3 + n)),
                )),
                Box::new(Expr::Const(2.0)),
            )),
        )),
    };
    Expr::Div(Box::new(sum), Box::new(Expr::Const(n as f64)))
}

/// One patch-embedding element in the induced language (idea #19): the
/// linear projection of `patch_tokens` for patch (ph, pw), output dim o,
/// token j (for the position embedding), all runtime inputs.
/// Layout: `[pixels (3*img²), W (embed·3·patch² row-major), b (embed),
/// ph, pw, o, j, pos (...)]`. The bounded fold runs over the 3·patch²
/// patch inputs; channel/kernel offsets are derived in-fold from the
/// iteration index via `Floor`/`Div`/`Mod`-style arithmetic and read by
/// dynamic `Index`. Mirrors hand `patch_tokens` (zero pixels contribute
/// zero either way) plus the position add.
pub fn patch_embed_elem_expr(
    img: usize,
    patch: usize,
    embed: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let (s, p, e) = (img, patch, embed);
    let pp = p * p;
    let pixels = 3 * s * s;
    let wlen = e * 3 * pp;
    let ph_o = pixels + wlen + e;
    let (pw_o, o_o, j_o) = (ph_o + 1, ph_o + 2, ph_o + 3);
    let pos_base = ph_o + 4;
    // Step scope: [acc, elem, i, outer...]; outer vars shifted by +3.
    let chan = Expr::Floor(Box::new(Expr::Div(
        Box::new(Expr::Var(2)),
        Box::new(Expr::Const(pp as f64)),
    )));
    let rem = Expr::Sub(
        Box::new(Expr::Var(2)),
        Box::new(Expr::Mul(
            Box::new(chan.clone()),
            Box::new(Expr::Const(pp as f64)),
        )),
    );
    let kh = Expr::Floor(Box::new(Expr::Div(
        Box::new(rem.clone()),
        Box::new(Expr::Const(p as f64)),
    )));
    let kw = Expr::Sub(
        Box::new(rem),
        Box::new(Expr::Mul(
            Box::new(kh.clone()),
            Box::new(Expr::Const(p as f64)),
        )),
    );
    let px_addr = Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Mul(
                Box::new(chan),
                Box::new(Expr::Const((s * s) as f64)),
            )),
            Box::new(Expr::Mul(
                Box::new(Expr::Add(
                    Box::new(Expr::Mul(
                        Box::new(Expr::Var(3 + ph_o)),
                        Box::new(Expr::Const(p as f64)),
                    )),
                    Box::new(kh),
                )),
                Box::new(Expr::Const(s as f64)),
            )),
        )),
        Box::new(Expr::Add(
            Box::new(Expr::Mul(
                Box::new(Expr::Var(3 + pw_o)),
                Box::new(Expr::Const(p as f64)),
            )),
            Box::new(kw),
        )),
    );
    let w_addr = Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Const(pixels as f64)),
            Box::new(Expr::Mul(
                Box::new(Expr::Var(3 + o_o)),
                Box::new(Expr::Const((3 * pp) as f64)),
            )),
        )),
        Box::new(Expr::Var(2)),
    );
    // Index reads the step scope, whose outer inputs are shifted by 3.
    let px_read = Expr::Index(Box::new(Expr::Add(
        Box::new(px_addr),
        Box::new(Expr::Const(3.0)),
    )));
    let w_read = Expr::Index(Box::new(Expr::Add(
        Box::new(w_addr),
        Box::new(Expr::Const(3.0)),
    )));
    let proj = Expr::Fold {
        count: 3 * pp,
        // init in outer scope: b[o] at pixels + wlen + o.
        init: Box::new(Expr::Index(Box::new(Expr::Add(
            Box::new(Expr::Const((pixels + wlen) as f64)),
            Box::new(Expr::Var(o_o)),
        )))),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(px_read), Box::new(w_read))),
        )),
    };
    let pos = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(Expr::Const(pos_base as f64)),
            Box::new(Expr::Mul(
                Box::new(Expr::Var(j_o)),
                Box::new(Expr::Const(e as f64)),
            )),
        )),
        Box::new(Expr::Var(o_o)),
    )));
    Expr::Add(Box::new(proj), Box::new(pos))
}

/// Shift free variables by `by` (embed a subtree built for one scope into
/// a scope three-or-more slots deeper, e.g. inside a fold step). Fold/FoldDyn
/// bound vars (0,1,2 in step scope) are not shifted; init scopes shift by
/// the enclosing bound. Used by the streaming builders below.
fn shift_vars(expr: &crate::assimilate::Expr, by: usize) -> crate::assimilate::Expr {
    fn sh(e: &crate::assimilate::Expr, by: usize, bound: usize) -> crate::assimilate::Expr {
        use crate::assimilate::Expr;
        match e {
            Expr::Var(i) => Expr::Var(if *i >= bound { *i + by } else { *i }),
            Expr::Const(_) | Expr::Call { .. } => e.clone(),
            Expr::Add(a, b) => Expr::Add(bx(a, by, bound), bx(b, by, bound)),
            Expr::Sub(a, b) => Expr::Sub(bx(a, by, bound), bx(b, by, bound)),
            Expr::Mul(a, b) => Expr::Mul(bx(a, by, bound), bx(b, by, bound)),
            Expr::Div(a, b) => Expr::Div(bx(a, by, bound), bx(b, by, bound)),
            Expr::Pow(a, b) => Expr::Pow(bx(a, by, bound), bx(b, by, bound)),
            Expr::Min(a, b) => Expr::Min(bx(a, by, bound), bx(b, by, bound)),
            Expr::Max(a, b) => Expr::Max(bx(a, by, bound), bx(b, by, bound)),
            Expr::Mod(a, b) => Expr::Mod(bx(a, by, bound), bx(b, by, bound)),
            Expr::Neg(a) => Expr::Neg(bx(a, by, bound)),
            Expr::Abs(a) => Expr::Abs(bx(a, by, bound)),
            Expr::Floor(a) => Expr::Floor(bx(a, by, bound)),
            Expr::Index(a) => Expr::Index(bx(a, by, bound)),
            Expr::Select(c, a, b) => Expr::Select(
                bx(c, by, bound),
                bx(a, by, bound),
                bx(b, by, bound),
            ),
            Expr::Fold { count, init, step } => Expr::Fold {
                count: *count,
                init: bx(init, by, bound),
                step: bx(step, by, bound + 3),
            },
            Expr::FoldDyn {
                count_var,
                init,
                step,
            } => Expr::FoldDyn {
                // count_var indexes the scope the fold was built for; when
                // the whole tree is embedded deeper by `by`, the count slot
                // moves with it only if it was a free (outer) reference.
                count_var: if *count_var >= bound {
                    *count_var + by
                } else {
                    *count_var
                },
                init: bx(init, by, bound),
                step: bx(step, by, bound + 3),
            },
            Expr::FoldN { count, init, step } => Expr::FoldN {
                count: bx(count, by, bound),
                init: bx(init, by, bound),
                step: bx(step, by, bound + 3),
            },
        }
    }
    fn bx(e: &crate::assimilate::Expr, by: usize, bound: usize) -> Box<crate::assimilate::Expr> {
        Box::new(sh(e, by, bound))
    }
    sh(expr, by, 0)
}

/// One layernorm element of token `j` in the induced language (idea #19
/// streaming): `j`/`d` are index expressions in the current scope; the
/// mean/var aggregations are bounded folds over the token's embedding,
/// read by dynamic `Index` at `raw_base + j*embed + dd`. Bases are outer
/// layout offsets; embed `n` via `shift_vars` when used inside deeper
/// fold steps.
#[allow(clippy::too_many_arguments)]
fn ln_elem(
    j: crate::assimilate::Expr,
    d: crate::assimilate::Expr,
    raw_base: usize,
    lnw_base: usize,
    lnb_base: usize,
    n: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let c = Expr::Const;
    // Token element dd read inside a fold step `depth` scopes below the
    // root scope: Index base raw_base+depth, j shifted by depth.
    let tok_elem_at = |depth: usize| {
        Expr::Index(Box::new(Expr::Add(
            Box::new(Expr::Add(
                Box::new(c((raw_base + depth) as f64)),
                Box::new(Expr::Mul(
                    Box::new(c(n as f64)),
                    Box::new(shift_vars(&j, depth)),
                )),
            )),
            Box::new(Expr::Var(2)),
        )))
    };
    // Mean fold whose step scope sits `depth` below root.
    let mean_at = |depth: usize| {
        Expr::Div(
            Box::new(Expr::Fold {
                count: n,
                init: Box::new(c(0.0)),
                step: Box::new(Expr::Add(
                    Box::new(Expr::Var(0)),
                    Box::new(tok_elem_at(depth)),
                )),
            }),
            Box::new(c(n as f64)),
        )
    };
    let mean = mean_at(3);
    let var = Expr::Div(
        Box::new(Expr::Fold {
            count: n,
            init: Box::new(c(0.0)),
            step: Box::new(Expr::Add(
                Box::new(Expr::Var(0)),
                Box::new(Expr::Pow(
                    Box::new(Expr::Sub(
                        Box::new(tok_elem_at(3)),
                        Box::new(mean_at(6)),
                    )),
                    Box::new(c(2.0)),
                )),
            )),
        }),
        Box::new(c(n as f64)),
    );
    let x = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(c(raw_base as f64)),
            Box::new(Expr::Mul(Box::new(c(n as f64)), Box::new(j.clone()))),
        )),
        Box::new(d.clone()),
    )));
    let w = Expr::Index(Box::new(Expr::Add(
        Box::new(c(lnw_base as f64)),
        Box::new(d.clone()),
    )));
    let b = Expr::Index(Box::new(Expr::Add(
        Box::new(c(lnb_base as f64)),
        Box::new(d),
    )));
    Expr::Add(
        Box::new(Expr::Mul(
            Box::new(Expr::Mul(
                Box::new(Expr::Sub(Box::new(x), Box::new(mean))),
                Box::new(Expr::Pow(
                    Box::new(Expr::Add(Box::new(var), Box::new(c(1e-6)))),
                    Box::new(c(-0.5)),
                )),
            )),
            Box::new(w),
        )),
        Box::new(b),
    )
}

/// Layout bases for the streaming attention builders (idea #19): outer
/// inputs are `[T, i, head, raw tokens (max_tokens × embed), ln1_w, ln1_b,
/// qkv_w (3E²), qkv_b (3E)]` (denominator builder appends `m` last).
struct StreamBases {
    raw: usize,
    lnw: usize,
    lnb: usize,
    qkvw: usize,
    qkvb: usize,
}

fn stream_bases(embed: usize, max_tokens: usize) -> StreamBases {
    let raw = 3;
    let lnw = raw + max_tokens * embed;
    let lnb = lnw + embed;
    let qkvw = lnb + embed;
    let qkvb = qkvw + 3 * embed * embed;
    StreamBases {
        raw,
        lnw,
        lnb,
        qkvw,
        qkvb,
    }
}

/// QKV projection element for token `j`, kind offset `kind_off`
/// (0=Q, E=K, 2E=V), component `d`, in the induced language (idea #19
/// streaming): layernorm(token_j) via `ln_elem`, then a bounded fold over
/// embed dims reading W by dynamic index. `j`/`head` are expressions in
/// the caller scope; `root_off` is that scope's offset from outer.
#[allow(clippy::too_many_arguments)]
fn stream_qkv_elem(
    kind_off: usize,
    d: usize,
    j: crate::assimilate::Expr,
    head: crate::assimilate::Expr,
    root_off: usize,
    embed: usize,
    hd: usize,
    b: &StreamBases,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let c = Expr::Const;
    let init = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(c((b.qkvb + root_off + kind_off + d) as f64)),
            Box::new(Expr::Mul(
                Box::new(head.clone()),
                Box::new(c(hd as f64)),
            )),
        )),
        Box::new(c(0.0)),
    )));
    // ln(token_j)[e] inside the fold step (root_off+3): j/head shifted.
    let ln_e = ln_elem(
        shift_vars(&j, 3),
        Expr::Var(2),
        b.raw + root_off + 3,
        b.lnw + root_off + 3,
        b.lnb + root_off + 3,
        embed,
    );
    // W[(kind_off + head*hd + d), e] at step scope (root_off+3).
    let w_read = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(c((b.qkvw + root_off + 3 + kind_off * embed) as f64)),
            Box::new(Expr::Mul(
                Box::new(c(embed as f64)),
                Box::new(Expr::Add(
                    Box::new(Expr::Mul(
                        Box::new(shift_vars(&head, 3)),
                        Box::new(c(hd as f64)),
                    )),
                    Box::new(c(d as f64)),
                )),
            )),
        )),
        Box::new(Expr::Var(2)),
    )));
    Expr::Fold {
        count: embed,
        init: Box::new(init),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(ln_e), Box::new(w_read))),
        )),
    }
}

/// Attention score of token j for query i (head from `head` expr) computed
/// streaming from raw tokens: layernorm + QKV projection + unrolled dot,
/// all inline in the current scope (idea #19). `root_off` is the current
/// scope's offset from outer.
#[allow(clippy::too_many_arguments)]
fn stream_score(
    i: crate::assimilate::Expr,
    j: crate::assimilate::Expr,
    head: crate::assimilate::Expr,
    root_off: usize,
    embed: usize,
    hd: usize,
    b: &StreamBases,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let mut sum: Option<Expr> = None;
    for d in 0..hd {
        let q = stream_qkv_elem(0, d, i.clone(), head.clone(), root_off, embed, hd, b);
        let k = stream_qkv_elem(embed, d, j.clone(), head.clone(), root_off, embed, hd, b);
        let term = Expr::Mul(Box::new(q), Box::new(k));
        sum = Some(match sum {
            None => term,
            Some(s) => Expr::Add(Box::new(s), Box::new(term)),
        });
    }
    Expr::Mul(
        Box::new(Expr::Const(1.0 / (hd as f64).sqrt())),
        Box::new(sum.expect("hd >= 1")),
    )
}

/// Streaming max-score pass over raw tokens (idea #19): layout
/// `[T, i, head, raw tokens, ln1_w, ln1_b, qkv_w, qkv_b]`; FoldDyn over
/// runtime T tokens of the inline ln→QKV→score computation.
pub fn stream_max_expr(embed: usize, heads: usize, max_tokens: usize) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let _ = max_tokens;
    let hd = embed / heads;
    let b = stream_bases(embed, max_tokens);
    let first = stream_score(
        Expr::Var(1),
        Expr::Const(0.0),
        Expr::Var(2),
        0,
        embed,
        hd,
        &b,
    );
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(first),
        step: Box::new(Expr::Max(
            Box::new(Expr::Var(0)),
            Box::new(stream_score(
                Expr::Var(4),
                Expr::Var(2),
                Expr::Var(5),
                3,
                embed,
                hd,
                &b,
            )),
        )),
    }
}

/// Streaming softmax denominator over raw tokens (idea #19): layout of
/// `stream_max_expr` plus `m` appended last; FoldDyn sum of
/// exp(score_j − m) with ln→QKV→score computed inline per token.
pub fn stream_denom_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let b = stream_bases(embed, max_tokens);
    let m_outer = b.qkvb + 3 * embed;
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Pow(
                Box::new(Expr::Const(std::f64::consts::E)),
                Box::new(Expr::Sub(
                    Box::new(stream_score(
                        Expr::Var(4),
                        Expr::Var(2),
                        Expr::Var(5),
                        3,
                        embed,
                        hd,
                        &b,
                    )),
                    Box::new(Expr::Var(3 + m_outer)),
                )),
            )),
        )),
    }
}

/// Streaming attention numerator for one output element (idea #19 block
/// composition): layout of `stream_denom_expr` plus m last; FoldDyn over
/// runtime T accumulating exp(score_j − m) · V_j[d_local], with
/// ln→QKV→score computed inline per token. Divide by
/// `stream_denom_expr` (same layout) for the softmax-weighted element.
pub fn stream_numer_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
    d_local: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let b = stream_bases(embed, max_tokens);
    let m_outer = b.qkvb + 3 * embed;
    let score = stream_score(
        Expr::Var(4),
        Expr::Var(2),
        Expr::Var(5),
        3,
        embed,
        hd,
        &b,
    );
    let exp_term = Expr::Pow(
        Box::new(Expr::Const(std::f64::consts::E)),
        Box::new(Expr::Sub(
            Box::new(score),
            Box::new(Expr::Var(3 + m_outer)),
        )),
    );
    let v_read = stream_qkv_elem(2 * embed, d_local, Expr::Var(2), Expr::Var(5), 3, embed, hd, &b);
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(exp_term), Box::new(v_read))),
        )),
    }
}

/// Streaming attention output element (idea #19 block composition):
/// numerator/denominator division over the shared streaming layout —
/// one Expr computing Σ_j softmax_j · V_j[d_local] for the query token
/// at input slot 1 and head at slot 2, over runtime T raw tokens.
pub fn stream_attn_out_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
    d_local: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::Div(
        Box::new(stream_numer_expr(embed, heads, max_tokens, d_local)),
        Box::new(stream_denom_expr(embed, heads, max_tokens)),
    )
}

/// Cached layernorm element (idea #19 streaming optimization): like
/// `ln_elem`, but mean/var are read from precomputed cache slots
/// (`mean_base + j`, `var_base + j`) instead of recomputing aggregation
/// folds per element. Bases are indices in the caller's root scope.
#[allow(clippy::too_many_arguments)]
fn ln_elem_cached(
    j: crate::assimilate::Expr,
    d: crate::assimilate::Expr,
    raw_base: usize,
    mean_base: usize,
    var_base: usize,
    lnw_base: usize,
    lnb_base: usize,
    n: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let c = Expr::Const;
    let idx = |base: usize, off: Expr| {
        Expr::Index(Box::new(Expr::Add(Box::new(c(base as f64)), Box::new(off))))
    };
    let x = idx(
        raw_base,
        Expr::Add(
            Box::new(Expr::Mul(Box::new(c(n as f64)), Box::new(j.clone()))),
            Box::new(d.clone()),
        ),
    );
    let mean = idx(mean_base, j.clone());
    let var = idx(var_base, j);
    let w = idx(lnw_base, d.clone());
    let b = idx(lnb_base, d);
    Expr::Add(
        Box::new(Expr::Mul(
            Box::new(Expr::Mul(
                Box::new(Expr::Sub(Box::new(x), Box::new(mean))),
                Box::new(Expr::Pow(
                    Box::new(Expr::Add(Box::new(var), Box::new(c(1e-6)))),
                    Box::new(c(-0.5)),
                )),
            )),
            Box::new(w),
        )),
        Box::new(b),
    )
}

/// Layout bases for the cached streaming builders: outer inputs are
/// `[T, i, head, raw tokens, means, vars, ln1_w, ln1_b, qkv_w, qkv_b]`
/// (denominator/numerator append `m` last).
struct Stream2Bases {
    raw: usize,
    meanb: usize,
    varb: usize,
    lnw: usize,
    lnb: usize,
    qkvw: usize,
    qkvb: usize,
}

fn stream2_bases(embed: usize, max_tokens: usize) -> Stream2Bases {
    let raw = 3;
    let meanb = raw + max_tokens * embed;
    let varb = meanb + max_tokens;
    let lnw = varb + max_tokens;
    let lnb = lnw + embed;
    let qkvw = lnb + embed;
    let qkvb = qkvw + 3 * embed * embed;
    Stream2Bases {
        raw,
        meanb,
        varb,
        lnw,
        lnb,
        qkvw,
        qkvb,
    }
}

/// QKV projection element over cached-LN tokens (idea #19): like
/// `stream_qkv_elem` but reads layernorm output from cache slots, so the
/// per-token mean/var folds run once (host-side via the aggregation
/// kernels) instead of per element.
#[allow(clippy::too_many_arguments)]
fn stream2_qkv_elem(
    kind_off: usize,
    d: usize,
    j: crate::assimilate::Expr,
    head: crate::assimilate::Expr,
    root_off: usize,
    embed: usize,
    hd: usize,
    b: &Stream2Bases,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let c = Expr::Const;
    let init = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(c((b.qkvb + root_off + kind_off + d) as f64)),
            Box::new(Expr::Mul(
                Box::new(head.clone()),
                Box::new(c(hd as f64)),
            )),
        )),
        Box::new(c(0.0)),
    )));
    let ln_e = ln_elem_cached(
        shift_vars(&j, 3),
        Expr::Var(2),
        b.raw + root_off + 3,
        b.meanb + root_off + 3,
        b.varb + root_off + 3,
        b.lnw + root_off + 3,
        b.lnb + root_off + 3,
        embed,
    );
    let w_read = Expr::Index(Box::new(Expr::Add(
        Box::new(Expr::Add(
            Box::new(c((b.qkvw + root_off + 3 + kind_off * embed) as f64)),
            Box::new(Expr::Mul(
                Box::new(c(embed as f64)),
                Box::new(Expr::Add(
                    Box::new(Expr::Mul(
                        Box::new(shift_vars(&head, 3)),
                        Box::new(c(hd as f64)),
                    )),
                    Box::new(c(d as f64)),
                )),
            )),
        )),
        Box::new(Expr::Var(2)),
    )));
    Expr::Fold {
        count: embed,
        init: Box::new(init),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(ln_e), Box::new(w_read))),
        )),
    }
}

/// Streaming attention score over cached-LN tokens (idea #19): unrolled
/// dot of Q_i and K_j projections from `stream2_qkv_elem`.
#[allow(clippy::too_many_arguments)]
fn stream2_score(
    i: crate::assimilate::Expr,
    j: crate::assimilate::Expr,
    head: crate::assimilate::Expr,
    root_off: usize,
    embed: usize,
    hd: usize,
    b: &Stream2Bases,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let mut sum: Option<Expr> = None;
    for d in 0..hd {
        let q = stream2_qkv_elem(0, d, i.clone(), head.clone(), root_off, embed, hd, b);
        let k = stream2_qkv_elem(embed, d, j.clone(), head.clone(), root_off, embed, hd, b);
        let term = Expr::Mul(Box::new(q), Box::new(k));
        sum = Some(match sum {
            None => term,
            Some(s) => Expr::Add(Box::new(s), Box::new(term)),
        });
    }
    Expr::Mul(
        Box::new(Expr::Const(1.0 / (hd as f64).sqrt())),
        Box::new(sum.expect("hd >= 1")),
    )
}

/// Cached streaming max pass (idea #19): layout of `stream2_bases`;
/// FoldDyn max over runtime T tokens of the inline score.
pub fn stream2_max_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let b = stream2_bases(embed, max_tokens);
    let first = stream2_score(Expr::Var(1), Expr::Const(0.0), Expr::Var(2), 0, embed, hd, &b);
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(first),
        step: Box::new(Expr::Max(
            Box::new(Expr::Var(0)),
            Box::new(stream2_score(
                Expr::Var(4),
                Expr::Var(2),
                Expr::Var(5),
                3,
                embed,
                hd,
                &b,
            )),
        )),
    }
}

/// Cached streaming denominator (idea #19): layout plus m appended last.
pub fn stream2_denom_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let b = stream2_bases(embed, max_tokens);
    let m_step = Expr::Var(3 + b.qkvb + 3 * embed);
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Pow(
                Box::new(Expr::Const(std::f64::consts::E)),
                Box::new(Expr::Sub(
                    Box::new(stream2_score(
                        Expr::Var(4),
                        Expr::Var(2),
                        Expr::Var(5),
                        3,
                        embed,
                        hd,
                        &b,
                    )),
                    Box::new(m_step),
                )),
            )),
        )),
    }
}

/// Cached streaming numerator (idea #19): Σ exp(score_j − m)·V_j[d_local].
pub fn stream2_numer_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
    d_local: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    let hd = embed / heads;
    let b = stream2_bases(embed, max_tokens);
    let m_step = Expr::Var(3 + b.qkvb + 3 * embed);
    let exp_term = Expr::Pow(
        Box::new(Expr::Const(std::f64::consts::E)),
        Box::new(Expr::Sub(
            Box::new(stream2_score(
                Expr::Var(4),
                Expr::Var(2),
                Expr::Var(5),
                3,
                embed,
                hd,
                &b,
            )),
            Box::new(m_step),
        )),
    );
    let v_read = stream2_qkv_elem(
        2 * embed,
        d_local,
        Expr::Var(2),
        Expr::Var(5),
        3,
        embed,
        hd,
        &b,
    );
    Expr::FoldDyn {
        count_var: 0,
        init: Box::new(Expr::Const(0.0)),
        step: Box::new(Expr::Add(
            Box::new(Expr::Var(0)),
            Box::new(Expr::Mul(Box::new(exp_term), Box::new(v_read))),
        )),
    }
}

/// Cached streaming attention output element (idea #19): numerator /
/// denominator over the cached streaming layout.
pub fn stream2_attn_out_expr(
    embed: usize,
    heads: usize,
    max_tokens: usize,
    d_local: usize,
) -> crate::assimilate::Expr {
    use crate::assimilate::Expr;
    Expr::Div(
        Box::new(stream2_numer_expr(embed, heads, max_tokens, d_local)),
        Box::new(stream2_denom_expr(embed, heads, max_tokens)),
    )
}

/// Idea #19 host driver: full transformer block over a runtime-length
/// token stream, orchestrating the induced streaming kernels. Host feeds
/// the stream and moves data between stages; all math (LN aggregation,
/// attention softmax, linear/FFN projections) runs in induced kernels.
/// Returns `[T][E]` block output.
#[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub fn stream_block_full(
    tokens: &[Vec<f64>],
    heads: usize,
    ln1_w: &[f64],
    ln1_b: &[f64],
    ln2_w: &[f64],
    ln2_b: &[f64],
    qkv_w: &[f64],
    qkv_b: &[f64],
    out_w: &[f64],
    out_b: &[f64],
    ffn_w1: &[f64],
    ffn_b1: &[f64],
    ffn_w2: &[f64],
    ffn_b2: &[f64],
) -> Vec<Vec<f64>> {
    let t_len = tokens.len();
    let embed = tokens[0].len();
    let hd = embed / heads;
    let ffn = ffn_w1.len() / embed;
    let max_tokens = t_len;
    let eps = 1e-6f64;

    // 1. Per-token LN1 mean/var via induced aggregation kernels.
    let mut means = vec![0.0f64; t_len];
    let mut vars = vec![0.0f64; t_len];
    for (j, t) in tokens.iter().enumerate() {
        means[j] = layernorm_mean_expr(embed).eval(t).unwrap();
        let mut vi = t.clone();
        vi.push(means[j]);
        vars[j] = layernorm_var_expr(embed).eval(&vi).unwrap();
    }

    // 2. Cached streaming attention: score/denom/numer via induced folds.
    let max_expr = stream2_max_expr(embed, heads, max_tokens);
    let mut attn_out = vec![vec![0.0f64; embed]; t_len];
    for i in 0..t_len {
        let mut inp: Vec<f64> = vec![t_len as f64, i as f64, 0.0];
        for t in tokens {
            inp.extend(t.iter().copied());
        }
        while inp.len() < 3 + max_tokens * embed {
            inp.push(0.0);
        }
        inp.extend(means.iter().copied());
        inp.extend(vars.iter().copied());
        inp.extend(ln1_w.iter().copied());
        inp.extend(ln1_b.iter().copied());
        inp.extend(qkv_w.iter().copied());
        inp.extend(qkv_b.iter().copied());
        for g in 0..embed {
            inp[2] = (g / hd) as f64;
            let m = max_expr.eval(&inp).unwrap();
            let mut inp_m = inp.clone();
            inp_m.push(m);
            attn_out[i][g] = stream2_attn_out_expr(embed, heads, max_tokens, g % hd)
                .eval(&inp_m)
                .unwrap();
        }
    }

    // 3. Out-projection + residual via induced linear_elem kernel.
    let lin = |t: &[f64], w: &[f64], b: &[f64], out_dim: usize| -> Vec<f64> {
        let expr = linear_elem_expr(t.len());
        (0..out_dim)
            .map(|o| {
                let mut v: Vec<f64> = t.to_vec();
                v.extend(w[o * t.len()..(o + 1) * t.len()].iter().copied());
                v.push(b[o]);
                expr.eval(&v).unwrap()
            })
            .collect()
    };
    let mut out = tokens.to_vec();
    for i in 0..t_len {
        let proj = lin(&attn_out[i], out_w, out_b, embed);
        for d in 0..embed {
            out[i][d] += proj[d];
        }
    }

    // 4. LN2 + FFN + residual via induced kernels.
    for i in 0..t_len {
        let m2 = layernorm_mean_expr(embed).eval(&out[i]).unwrap();
        let mut vi = out[i].clone();
        vi.push(m2);
        let v2 = layernorm_var_expr(embed).eval(&vi).unwrap();
        let mut n2 = vec![0.0f64; embed];
        for d in 0..embed {
            n2[d] = (out[i][d] - m2) / (v2 + eps).sqrt() * ln2_w[d] + ln2_b[d];
        }
        let mut finp = n2.clone();
        finp.extend(ffn_w1.iter().copied());
        finp.extend(ffn_b1.iter().copied());
        finp.extend(ffn_w2.iter().copied());
        finp.extend(ffn_b2.iter().copied());
        for d in 0..embed {
            out[i][d] += ffn_elem_expr(embed, ffn, d).eval(&finp).unwrap();
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    fn model_path() -> Option<String> {
        let p = std::env::var("MOSAIC_JEPA")
            .unwrap_or_else(|_| "models/lejepa-vits16-pretrain-in1k-f16.gguf".to_string());
        if std::path::Path::new(&p).exists() {
            Some(p)
        } else {
            None
        }
    }

    fn load() -> Option<JepaEncoder> {
        let path = model_path()?;
        let g = Gguf::parse(std::fs::read(path).ok()?).ok()?;
        Some(JepaEncoder::from_gguf(&g).unwrap())
    }

    fn pseudo_image(seed: f32) -> Vec<f32> {
        (0..3 * 224 * 224)
            .map(|i| ((i as f32 * 0.001 + seed).sin()) * 0.5)
            .collect()
    }

    #[test]
    fn linear_matches_hand_computation() {
        // W stored as [out][in]: out0 = [1,2], out1 = [3,4]
        let w = vec![1.0, 2.0, 3.0, 4.0];
        let b = vec![0.5, -0.5];
        assert_eq!(linear(&[1.0, 1.0], &w, &b, 2), vec![3.5, 6.5]);
    }

    #[test]
    fn layernorm_normalizes() {
        let y = layernorm(&[1.0, 2.0, 3.0], &[1.0, 1.0, 1.0], &[0.0, 0.0, 0.0], 1e-6);
        let mean: f32 = y.iter().sum::<f32>() / 3.0;
        assert!(mean.abs() < 1e-5);
        assert!(y[0] < y[1] && y[1] < y[2]);
    }

    #[test]
    fn gelu_is_smooth_and_bounded() {
        assert!((gelu_erf(0.0) - 0.0).abs() < 1e-6);
        assert!((gelu_erf(1.0) - 0.8413).abs() < 1e-3);
        assert!(gelu_erf(-5.0).abs() < 1e-5);
    }

    #[test]
    fn forward_is_deterministic_and_finite() {
        let Some(enc) = load() else {
            eprintln!("skip: JEPA GGUF not found");
            return;
        };
        let img = pseudo_image(0.0);
        let a = enc.forward(&img);
        let b = enc.forward(&img);
        assert_eq!(a.len(), enc.cfg.embed);
        assert!(a.iter().all(|v| v.is_finite()));
        assert_eq!(a, b, "forward must be deterministic");
        let c = enc.forward(&pseudo_image(1.0));
        assert_ne!(a, c, "different images must give different embeddings");
    }

    #[test]
    fn grounded_examples_embed_and_truncate() {
        // Fake embedder stands in for JepaEncoder::forward in tests (the
        // real GGUF is absent here): descriptor = [x, x^2, x^3].
        let images = vec![(vec![3.0f32], 9.0), (vec![4.0f32], 16.0)];
        let rows = grounded_examples(&images, |v| vec![v[0], v[0] * v[0], v[0] * v[0] * v[0]], 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].inputs, vec![3.0, 9.0]);
        assert_eq!(rows[0].output, 9.0);
        assert_eq!(rows[1].inputs, vec![4.0, 16.0]);
        // Grounded rows feed plain induction (arity = dims).
        let m = crate::assimilate::induce(&rows, 2, 5).expect("grounded method");
        assert_eq!(crate::assimilate::pass_rate(&m, &rows), 1.0);
    }

    #[test]
    fn grounded_rows_with_real_encoder() {
        let Some(enc) = load() else {
            eprintln!("skip: JEPA GGUF not found");
            return;
        };
        let images = vec![(pseudo_image(0.0), 3.5)];
        let rows = grounded_rows(&images, &enc, 4);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].inputs.len(), 4);
        assert!(rows[0].inputs.iter().all(|v| v.is_finite()));
        assert_eq!(rows[0].output, 3.5);
    }

    #[test]
    fn gelu_expr_matches_hand_kernel() {
        let expr = gelu_expr();
        assert_eq!(expr.arity(), 1);
        for x in [-3.0f32, -2.0, -1.0, -0.5, -0.1, 0.1, 0.5, 1.0, 2.0, 3.0] {
            let got = expr.eval(&[x as f64]).expect("gelu defined for x != 0");
            let want = gelu_erf(x) as f64;
            assert!((got - want).abs() < 1e-5, "x={x} got {got} want {want}");
        }
        assert_eq!(
            expr.eval(&[0.0]),
            Some(0.0),
            "Select-based sign gives gelu(0) = 0 exactly"
        );
    }

    #[test]
    fn layernorm_elem_expr_matches_hand_kernel() {
        let x = vec![1.0f32, 2.0, 3.0, 4.0];
        let w = vec![1.0f32, 0.5, -1.0, 2.0];
        let b = vec![0.1f32, -0.2, 0.3, 0.0];
        let hand = layernorm(&x, &w, &b, 1e-6);
        let expr = layernorm_elem_expr();
        let n = x.len() as f32;
        let mean = x.iter().sum::<f32>() / n;
        let var = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
        for i in 0..x.len() {
            let got = expr
                .eval(&[
                    x[i] as f64,
                    mean as f64,
                    var as f64,
                    w[i] as f64,
                    b[i] as f64,
                ])
                .expect("layernorm element evaluates");
            assert!(
                (got - hand[i] as f64).abs() < 1e-6,
                "i={i} got {got} want {}",
                hand[i]
            );
        }
    }

    #[test]
    fn softmax_kernels_match_hand_softmax() {
        let x = vec![1.0f32, 2.0, 3.0, 4.0];
        let n = x.len();
        let mut hand = x.clone();
        softmax(&mut hand);
        let inputs = |extra: &[f64]| -> Vec<f64> {
            x.iter()
                .map(|v| *v as f64)
                .chain(extra.iter().copied())
                .collect()
        };
        let max_expr = softmax_max_expr(n);
        assert_eq!(max_expr.arity(), n);
        let m = max_expr.eval(&inputs(&[])).unwrap();
        assert_eq!(m, 4.0);
        let sum_expr = softmax_sum_expr(n);
        assert_eq!(sum_expr.arity(), n + 1);
        let s = sum_expr.eval(&inputs(&[m])).unwrap();
        let elem_expr = softmax_elem_expr(n);
        assert_eq!(elem_expr.arity(), n + 3);
        for j in 0..n {
            let got = elem_expr.eval(&inputs(&[j as f64, m, s])).unwrap();
            assert!(
                (got - hand[j] as f64).abs() < 1e-6,
                "j={j} got {got} want {}",
                hand[j]
            );
        }
        // Text round-trip through the stored form.
        assert_eq!(
            crate::assimilate::Expr::parse(&elem_expr.to_text()).unwrap(),
            elem_expr
        );
    }

    #[test]
    fn attention_denom_matches_hand_loop_at_variable_lengths() {
        // Layout: [s0, s1, s2, T] with count_var = 3.
        let expr = attention_denom_expr(3);
        let want3: f64 = [0.0f64, 1.0, 2.0].iter().map(|s| s.exp()).sum();
        let got3 = expr.eval(&[0.0, 1.0, 2.0, 3.0]).unwrap();
        assert!((got3 - want3).abs() < 1e-12, "T=3: {got3} vs {want3}");
        // Same method, T=2: the third slot is ignored.
        let want2: f64 = [0.0f64, 1.0].iter().map(|s| s.exp()).sum();
        let got2 = expr.eval(&[0.0, 1.0, 99.0, 2.0]).unwrap();
        assert!((got2 - want2).abs() < 1e-12, "T=2: {got2} vs {want2}");
        assert_eq!(expr.eval(&[0.0, 1.0, 5.0]), None, "count slot missing");
    }

    #[test]
    fn attention_kernels_match_hand_attention() {
        // Single head, hd=2, T=3 runtime tokens — mirrors the math in
        // `JepaEncoder::attention` (scores, softmax, weighted sum).
        let hd = 2usize;
        let q = [0.5f32, -1.0];
        let ks = [[1.0f32, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let vs = [[10.0f32, 20.0], [30.0, 40.0], [50.0, 60.0]];
        let t = ks.len();
        let scale = 1.0f32 / (hd as f32).sqrt();
        let mut scores = vec![0.0f32; t];
        for (j, k) in ks.iter().enumerate() {
            scores[j] = scale * (0..hd).map(|d| q[d] * k[d]).sum::<f32>();
        }
        let mut hand_w = scores.clone();
        softmax(&mut hand_w);
        let hand_out = |d: usize| (0..t).map(|j| hand_w[j] * vs[j][d]).sum::<f32>();

        // Induced-language composition: score -> weight -> weighted sum.
        let score_expr = attention_score_expr(hd);
        let induced: Vec<f64> = ks
            .iter()
            .map(|k| {
                let mut inp: Vec<f64> = q.iter().map(|v| *v as f64).collect();
                inp.extend(k.iter().map(|v| *v as f64));
                inp.push(scale as f64);
                score_expr.eval(&inp).unwrap()
            })
            .collect();
        for j in 0..t {
            assert!(
                (induced[j] - scores[j] as f64).abs() < 1e-9,
                "score {j}: {} vs {}",
                induced[j],
                scores[j]
            );
        }
        let m = softmax_max_expr(t).eval(&induced).unwrap();
        let max_tokens = 4;
        let weight_expr = attention_weight_expr(max_tokens);
        let weights: Vec<f64> = (0..t)
            .map(|j| {
                let mut inp = induced.clone();
                inp.resize(max_tokens, 999.0);
                inp.extend([t as f64, j as f64, m]);
                weight_expr.eval(&inp).unwrap()
            })
            .collect();
        for j in 0..t {
            assert!(
                (weights[j] - hand_w[j] as f64).abs() < 1e-6,
                "weight {j}: {} vs {}",
                weights[j],
                hand_w[j]
            );
        }
        for d in 0..hd {
            let out_expr = attention_out_expr(hd, d, max_tokens);
            let mut inp = weights.clone();
            inp.resize(max_tokens, 999.0);
            for v in vs.iter().flatten() {
                inp.push(*v as f64);
            }
            while inp.len() < max_tokens + max_tokens * hd {
                inp.push(999.0);
            }
            inp.push(t as f64);
            let got = out_expr.eval(&inp).unwrap();
            assert!(
                (got - hand_out(d) as f64).abs() < 1e-5,
                "out d={d}: {got} vs {}",
                hand_out(d)
            );
        }
    }

    #[test]
    fn attention_full_expr_matches_hand_multihead_attention() {
        // E=4, H=2 (hd=2), T=3 runtime tokens in a max_tokens=4 buffer.
        let (embed, heads, max_tokens) = (4usize, 2usize, 4usize);
        let t = 3usize;
        let qkv: Vec<Vec<f32>> = vec![
            vec![0.5, -1.0, 0.25, 2.0, 1.0, 0.0, -0.5, 0.75, 10.0, 20.0, 30.0, 40.0],
            vec![-0.25, 0.5, 1.5, -0.5, 0.0, 1.0, 0.5, -1.0, 50.0, 60.0, 70.0, 80.0],
            vec![1.0, 0.5, -0.75, 0.25, 0.5, -1.0, 1.0, 0.5, 90.0, 15.0, 25.0, 35.0],
        ];
        let x = vec![vec![0.0f32; embed]; t];
        let hand = attention_heads(embed, heads, &x, &qkv);
        let max_expr = attention_max_expr(embed, heads);
        let out_expr = attention_full_out_expr(embed, heads, max_tokens);
        for i in 0..t {
            for g in 0..embed {
                // Layout: [T, i, g, token blocks (padded to max_tokens)]
                let mut inp: Vec<f64> = vec![t as f64, i as f64, g as f64];
                for row in &qkv {
                    inp.extend(row.iter().map(|v| *v as f64));
                }
                while inp.len() < 3 + max_tokens * 3 * embed {
                    inp.push(999.0);
                }
                let m = max_expr.eval(&inp).expect("max pass evaluates");
                inp.push(m);
                let got = out_expr.eval(&inp).expect("full attention evaluates");
                assert!(
                    (got - hand[i][g] as f64).abs() < 1e-4,
                    "out[{i}][{g}]: {got} vs {}",
                    hand[i][g]
                );
            }
        }
    }

    #[test]
    fn ffn_elem_matches_hand_linear_gelu_linear() {
        // Deterministic pseudo-random weights, E=4, FFN=8.
        let (embed, ffn) = (4usize, 8usize);
        let pseudo = |seed: f32, n: usize| -> Vec<f32> {
            (0..n)
                .map(|i| ((i as f32 + seed) * 0.37).sin() * 0.45)
                .collect()
        };
        let x = pseudo(1.0, embed);
        let w1 = pseudo(2.0, ffn * embed);
        let b1 = pseudo(3.0, ffn);
        let w2 = pseudo(4.0, embed * ffn);
        let b2 = pseudo(5.0, embed);
        // Hand reference: linear -> gelu -> linear (the `forward` MLP).
        let up = linear(&x, &w1, &b1, ffn);
        let act: Vec<f32> = up.iter().map(|v| gelu_erf(*v)).collect();
        let hand = linear(&act, &w2, &b2, embed);
        // Induced-language element kernel over the flat layout.
        let mut inputs: Vec<f64> = Vec::new();
        for part in [&x, &w1, &b1, &w2, &b2] {
            inputs.extend(part.iter().map(|v| *v as f64));
        }
        for j in 0..embed {
            let got = ffn_elem_expr(embed, ffn, j).eval(&inputs).unwrap();
            assert!(
                (got - hand[j] as f64).abs() < 1e-4,
                "out[{j}]: {got} vs {}",
                hand[j]
            );
        }
    }

    #[test]
    fn layernorm_aggregation_matches_hand_layernorm() {
        let x = vec![1.0f32, 2.0, 3.0, 4.0];
        let w = vec![1.0f32, 0.5, -1.0, 2.0];
        let b = vec![0.1f32, -0.2, 0.3, 0.0];
        let hand = layernorm(&x, &w, &b, 1e-6);
        let xf: Vec<f64> = x.iter().map(|v| *v as f64).collect();
        let mean = layernorm_mean_expr(x.len()).eval(&xf).unwrap();
        assert_eq!(mean, 2.5);
        let mut var_inp = xf.clone();
        var_inp.push(mean);
        let var = layernorm_var_expr(x.len()).eval(&var_inp).unwrap();
        assert!((var - 1.25).abs() < 1e-12, "var={var}");
        for i in 0..x.len() {
            let got = layernorm_elem_expr()
                .eval(&[xf[i], mean, var, w[i] as f64, b[i] as f64])
                .unwrap();
            assert!(
                (got - hand[i] as f64).abs() < 1e-6,
                "i={i} got {got} want {}",
                hand[i]
            );
        }
    }

    #[test]
    fn patch_embed_elem_matches_hand_patch_tokens() {
        let Some(enc) = load() else {
            eprintln!("skip: JEPA GGUF not found");
            return;
        };
        let (s, p, e) = (enc.cfg.img, enc.cfg.patch, enc.cfg.embed);
        let grid = s / p;
        let image = pseudo_image(0.0);
        let tokens = enc.patch_tokens(&image);
        let expr = patch_embed_elem_expr(s, p, e);
        let mut base: Vec<f64> = image.iter().map(|v| *v as f64).collect();
        base.extend(enc.patch_w.iter().map(|v| *v as f64));
        base.extend(enc.patch_b.iter().map(|v| *v as f64));
        for (ph, pw, o) in [(0usize, 0usize, 0usize), (1, 2, 5), (grid - 1, grid - 1, e - 1)] {
            let j = 1 + ph * grid + pw;
            let mut inp = base.clone();
            inp.extend([ph as f64, pw as f64, o as f64, j as f64]);
            inp.extend(enc.pos.iter().map(|v| *v as f64));
            let got = expr.eval(&inp).expect("patch element evaluates");
            assert!(
                (got - tokens[j][o] as f64).abs() < 1e-3,
                "ph={ph} pw={pw} o={o}: {got} vs {}",
                tokens[j][o]
            );
        }
    }

    #[test]
    fn linear_elem_matches_hand_linear() {
        let x = vec![0.5f32, -1.0, 2.0];
        let w = vec![1.0f32, 0.5, -0.25, 2.0, -1.0, 0.75]; // 2 rows x 3
        let b = vec![0.1f32, -0.2];
        let hand = linear(&x, &w, &b, 2);
        let expr = linear_elem_expr(3);
        for o in 0..2 {
            let mut inp: Vec<f64> = x.iter().map(|v| *v as f64).collect();
            inp.extend(w[o * 3..o * 3 + 3].iter().map(|v| *v as f64));
            inp.push(b[o] as f64);
            let got = expr.eval(&inp).unwrap();
            assert!(
                (got - hand[o] as f64).abs() < 1e-6,
                "o={o}: {got} vs {}",
                hand[o]
            );
        }
    }

    #[test]
    fn induced_mini_forward_matches_hand_composition() {
        // Tiny JEPA (img=8, patch=4 -> 4 patches + CLS = 5 tokens, E=4,
        // H=2, FFN=8, one block + final norm): every math op runs through
        // induced-language kernels; the host only moves data between
        // stages (as the real runtime would). Reference: hand kernels via
        // layernorm/linear/gelu_erf/attention_heads with the same weights.
        let (img, patch, embed, heads, ffn) = (8usize, 4usize, 4usize, 2usize, 8usize);
        let grid = img / patch;
        let ntok = grid * grid + 1;
        let pseudo = |seed: f32, n: usize| -> Vec<f32> {
            (0..n).map(|i| ((i as f32 + seed) * 0.37).sin() * 0.45).collect()
        };
        let image: Vec<f32> = (0..3 * img * img)
            .map(|i| ((i as f32) * 0.01).sin() * 0.5)
            .collect();
        let patch_w = pseudo(11.0, embed * 3 * patch * patch);
        let patch_b = pseudo(12.0, embed);
        let pos = pseudo(13.0, ntok * embed);
        let cls = pseudo(14.0, embed);
        let ln1w = pseudo(15.0, embed);
        let ln1b = pseudo(16.0, embed);
        let ln2w = pseudo(17.0, embed);
        let ln2b = pseudo(18.0, embed);
        let qkv_w = pseudo(19.0, 3 * embed * embed);
        let qkv_b = pseudo(20.0, 3 * embed);
        let ffn_w1 = pseudo(21.0, ffn * embed);
        let ffn_b1 = pseudo(22.0, ffn);
        let ffn_w2 = pseudo(23.0, embed * ffn);
        let ffn_b2 = pseudo(24.0, embed);

        // Hand patch embed (mirrors patch_tokens with these weights).
        let mut hand_tokens: Vec<Vec<f32>> = vec![cls.clone()];
        for ph in 0..grid {
            for pw in 0..grid {
                let mut t = patch_b.clone();
                for c in 0..3 {
                    for kh in 0..patch {
                        for kw in 0..patch {
                            let px = image
                                [c * img * img + (ph * patch + kh) * img + pw * patch + kw];
                            if px == 0.0 {
                                continue;
                            }
                            let base = c * patch * patch + kh * patch + kw;
                            for o in 0..embed {
                                t[o] += px * patch_w[o * 3 * patch * patch + base];
                            }
                        }
                    }
                }
                hand_tokens.push(t);
            }
        }
        for (j, t) in hand_tokens.iter_mut().enumerate() {
            for d in 0..embed {
                t[d] += pos[d + j * embed];
            }
        }
        let hand_block = |tokens: &Vec<Vec<f32>>| -> Vec<Vec<f32>> {
            let normed: Vec<Vec<f32>> = tokens
                .iter()
                .map(|t| layernorm(t, &ln1w, &ln1b, 1e-6))
                .collect();
            let qkv: Vec<Vec<f32>> = normed
                .iter()
                .map(|t| linear(t, &qkv_w, &qkv_b, 3 * embed))
                .collect();
            let attn = attention_heads(embed, heads, &normed, &qkv);
            let mut out: Vec<Vec<f32>> = tokens
                .iter()
                .zip(&attn)
                .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x + y).collect())
                .collect();
            let normed2: Vec<Vec<f32>> = out
                .iter()
                .map(|t| layernorm(t, &ln2w, &ln2b, 1e-6))
                .collect();
            for (i, t) in normed2.clone().iter().enumerate() {
                let up = linear(t, &ffn_w1, &ffn_b1, ffn);
                let act: Vec<f32> = up.iter().map(|v| gelu_erf(*v)).collect();
                let f = linear(&act, &ffn_w2, &ffn_b2, embed);
                for d in 0..embed {
                    out[i][d] += f[d];
                }
            }
            let ones = vec![1.0f32; embed];
            let zeros = vec![0.0f32; embed];
            out.iter()
                .map(|t| layernorm(t, &ones, &zeros, 1e-6))
                .collect()
        };
        let hand_final = hand_block(&hand_tokens);

        // Induced composition (host moves data; all math via Expr kernels).
        let ln = |t: &[f64], w: &[f32], b: &[f32]| -> Vec<f64> {
            let n = t.len();
            let mean = layernorm_mean_expr(n).eval(t).unwrap();
            let mut vi = t.to_vec();
            vi.push(mean);
            let var = layernorm_var_expr(n).eval(&vi).unwrap();
            (0..n)
                .map(|d| {
                    layernorm_elem_expr()
                        .eval(&[t[d], mean, var, w[d] as f64, b[d] as f64])
                        .unwrap()
                })
                .collect()
        };
        let lin = |t: &[f64], w: &[f32], b: &[f32], out_dim: usize| -> Vec<f64> {
            let expr = linear_elem_expr(t.len());
            (0..out_dim)
                .map(|o| {
                    let mut inp: Vec<f64> = t.to_vec();
                    inp.extend(
                        w[o * t.len()..o * t.len() + t.len()]
                            .iter()
                            .map(|v| *v as f64),
                    );
                    inp.push(b[o] as f64);
                    expr.eval(&inp).unwrap()
                })
                .collect()
        };
        // Patch embed (CLS row is a learned parameter: host copies it).
        let pexpr = patch_embed_elem_expr(img, patch, embed);
        let mut itokens: Vec<Vec<f64>> =
            vec![(0..embed).map(|d| cls[d] as f64 + pos[d] as f64).collect()];
        for ph in 0..grid {
            for pw in 0..grid {
                let j = 1 + ph * grid + pw;
                let row: Vec<f64> = (0..embed)
                    .map(|o| {
                        let mut inp: Vec<f64> = image.iter().map(|v| *v as f64).collect();
                        inp.extend(patch_w.iter().map(|v| *v as f64));
                        inp.extend(patch_b.iter().map(|v| *v as f64));
                        inp.extend([ph as f64, pw as f64, o as f64, j as f64]);
                        inp.extend(pos.iter().map(|v| *v as f64));
                        pexpr.eval(&inp).unwrap()
                    })
                    .collect();
                itokens.push(row);
            }
        }
        for (a, b) in itokens.iter().zip(&hand_tokens) {
            for d in 0..embed {
                assert!((a[d] - b[d] as f64).abs() < 1e-4, "patch token mismatch");
            }
        }
        // Block: ln1 -> qkv -> attention -> residual -> ln2 -> ffn -> residual.
        let normed: Vec<Vec<f64>> = itokens.iter().map(|t| ln(t, &ln1w, &ln1b)).collect();
        let qkv: Vec<Vec<f64>> = normed
            .iter()
            .map(|t| lin(t, &qkv_w, &qkv_b, 3 * embed))
            .collect();
        let max_expr = attention_max_expr(embed, heads);
        let out_expr = attention_full_out_expr(embed, heads, ntok);
        let mut out_tok: Vec<Vec<f64>> = itokens.clone();
        for i in 0..ntok {
            for g in 0..embed {
                let mut inp: Vec<f64> = vec![ntok as f64, i as f64, g as f64];
                for row in &qkv {
                    inp.extend(row.iter().copied());
                }
                let m = max_expr.eval(&inp).unwrap();
                inp.push(m);
                out_tok[i][g] += out_expr.eval(&inp).unwrap();
            }
        }
        let normed2: Vec<Vec<f64>> = out_tok.iter().map(|t| ln(t, &ln2w, &ln2b)).collect();
        for (i, t) in normed2.iter().enumerate() {
            let mut inp: Vec<f64> = t.clone();
            inp.extend(ffn_w1.iter().map(|v| *v as f64));
            inp.extend(ffn_b1.iter().map(|v| *v as f64));
            inp.extend(ffn_w2.iter().map(|v| *v as f64));
            inp.extend(ffn_b2.iter().map(|v| *v as f64));
            for d in 0..embed {
                out_tok[i][d] += ffn_elem_expr(embed, ffn, d).eval(&inp).unwrap();
            }
        }
        let ones = vec![1.0f32; embed];
        let zeros = vec![0.0f32; embed];
        let ifinal: Vec<Vec<f64>> = out_tok.iter().map(|t| ln(t, &ones, &zeros)).collect();
        for d in 0..embed {
            assert!(
                (ifinal[0][d] - hand_final[0][d] as f64).abs() < 1e-4,
                "CLS out[{d}]: {} vs {}",
                ifinal[0][d],
                hand_final[0][d]
            );
        }
    }

    #[test]
    fn ln_elem_matches_hand_layernorm_element() {
        use crate::assimilate::Expr;
        // Layout: [T, i, head, x(4), lnw(4), lnb(4)]; j=0, d=2 at outer scope.
        let x = [1.0f32, 2.0, 3.0, 4.0];
        let w = [1.0f32, 0.5, -1.0, 2.0];
        let b = [0.1f32, -0.2, 0.3, 0.0];
        let hand = layernorm(&x, &w, &b, 1e-6);
        let e = ln_elem(Expr::Const(0.0), Expr::Const(2.0), 3, 3 + 4, 3 + 8, 4);
        let mut inp: Vec<f64> = vec![0.0, 0.0, 0.0];
        inp.extend(x.iter().map(|v| *v as f64));
        inp.extend(w.iter().map(|v| *v as f64));
        inp.extend(b.iter().map(|v| *v as f64));
        let got = e.eval(&inp).unwrap();
        assert!((got - hand[2] as f64).abs() < 1e-6, "{got} vs {}", hand[2]);
    }

    #[test]
    fn stream_max_and_denom_match_hand_loop() {
        // Raw-token streaming: ln1 + QKV + score computed inline by
        // FoldDyn over runtime T (idea #19 token-stream). E=4,H=2,M=5,T=3.
        let (embed, heads, max_tokens) = (4usize, 2usize, 5usize);
        let hd = embed / heads;
        let pseudo = |seed: f32, n: usize| -> Vec<f32> {
            (0..n).map(|i| ((i as f32 + seed) * 0.37).sin() * 0.45).collect()
        };
        let raw: Vec<Vec<f32>> = (0..3)
            .map(|t| pseudo(30.0 + t as f32, embed))
            .collect();
        let lnw = pseudo(35.0, embed);
        let lnb = pseudo(36.0, embed);
        let qkvw = pseudo(37.0, 3 * embed * embed);
        let qkvb = pseudo(38.0, 3 * embed);
        let (i_q, head) = (1usize, 1usize);
        // Hand reference: ln -> qkv -> scores -> max/denominator.
        let normed: Vec<Vec<f32>> = raw
            .iter()
            .map(|t| layernorm(t, &lnw, &lnb, 1e-6))
            .collect();
        let qkv: Vec<Vec<f32>> = normed
            .iter()
            .map(|t| linear(t, &qkvw, &qkvb, 3 * embed))
            .collect();
        let scale = 1.0f32 / (hd as f32).sqrt();
        let off = head * hd;
        let scores: Vec<f64> = qkv
            .iter()
            .map(|row| {
                (0..hd)
                    .map(|d| (qkv[i_q][off + d] * row[embed + off + d] * scale) as f64)
                    .sum()
            })
            .collect();
        let m_hand = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let denom_hand: f64 = scores.iter().map(|s| (s - m_hand).exp()).sum();
        // Induced streaming layout: [T, i, head, raw(M*E padded), lnw, lnb, qkvw, qkvb]
        let mut inp: Vec<f64> = vec![3.0, i_q as f64, head as f64];
        for t in &raw {
            inp.extend(t.iter().map(|v| *v as f64));
        }
        while inp.len() < 3 + max_tokens * embed {
            inp.push(999.0);
        }
        inp.extend(lnw.iter().map(|v| *v as f64));
        inp.extend(lnb.iter().map(|v| *v as f64));
        inp.extend(qkvw.iter().map(|v| *v as f64));
        inp.extend(qkvb.iter().map(|v| *v as f64));
        let m = stream_max_expr(embed, heads, max_tokens)
            .eval(&inp)
            .expect("stream max evaluates");
        assert!((m - m_hand).abs() < 1e-6, "max {m} vs {m_hand}");
        inp.push(m);
        let denom = stream_denom_expr(embed, heads, max_tokens)
            .eval(&inp)
            .expect("stream denom evaluates");
        assert!(
            (denom - denom_hand).abs() < 1e-6,
            "denom {denom} vs {denom_hand}"
        );
    }

    #[test]
    fn induced_real_block0_cls_matches_hand_block() {
        // Gated real-weights equivalence (run with MOSAIC_JEPA set, release
        // profile recommended): block 0 of the real LeJEPA encoder for the
        // CLS token only, induced kernels vs hand forward-block math.
        // Patch embedding itself is covered by patch_embed_elem test.
        let Some(enc) = load() else {
            eprintln!("skip: JEPA GGUF not found");
            return;
        };
        let eps = enc.cfg.ln_eps;
        let e = enc.cfg.embed;
        assert!((eps - 1e-6).abs() < 1e-12, "elem kernel assumes eps=1e-6");
        let image = pseudo_image(0.0);
        let tokens = enc.patch_tokens(&image);
        let ntok = tokens.len();
        let blk = &enc.blocks[0];
        // Hand reference (mirrors forward() block 0 for the CLS row).
        let normed_h: Vec<Vec<f32>> = tokens
            .iter()
            .map(|t| layernorm(t, &blk.ln1_w, &blk.ln1_b, eps))
            .collect();
        let qkv_h: Vec<Vec<f32>> = normed_h
            .iter()
            .map(|t| linear(t, &blk.qkv_w, &blk.qkv_b, 3 * e))
            .collect();
        let attn_h = attention_heads(e, enc.cfg.heads, &normed_h, &qkv_h);
        let proj_h = linear(&attn_h[0], &blk.out_w, &blk.out_b, e);
        let resid_h: Vec<f32> = tokens[0]
            .iter()
            .zip(&proj_h)
            .map(|(a, b)| a + b)
            .collect();
        let normed2_h = layernorm(&resid_h, &blk.ln2_w, &blk.ln2_b, eps);
        let up_h = linear(&normed2_h, &blk.up_w, &blk.up_b, enc.cfg.ffn);
        let act_h: Vec<f32> = up_h.iter().map(|v| gelu_erf(*v)).collect();
        let down_h = linear(&act_h, &blk.down_w, &blk.down_b, e);
        let hand_cls: Vec<f64> = resid_h
            .iter()
            .zip(&down_h)
            .map(|(a, b)| (a + b) as f64)
            .collect();

        // Induced composition (host moves data; all math via Expr kernels).
        let ln = |t: &[f64], w: &[f32], b: &[f32]| -> Vec<f64> {
            let n = t.len();
            let mean = layernorm_mean_expr(n).eval(t).unwrap();
            let mut vi = t.to_vec();
            vi.push(mean);
            let var = layernorm_var_expr(n).eval(&vi).unwrap();
            (0..n)
                .map(|d| {
                    layernorm_elem_expr()
                        .eval(&[t[d], mean, var, w[d] as f64, b[d] as f64])
                        .unwrap()
                })
                .collect()
        };
        let lin = |t: &[f64], w: &[f32], b: &[f32], out_dim: usize| -> Vec<f64> {
            let expr = linear_elem_expr(t.len());
            (0..out_dim)
                .map(|o| {
                    let mut inp: Vec<f64> = t.to_vec();
                    inp.extend(
                        w[o * t.len()..o * t.len() + t.len()]
                            .iter()
                            .map(|v| *v as f64),
                    );
                    inp.push(b[o] as f64);
                    expr.eval(&inp).unwrap()
                })
                .collect()
        };
        let tokens64: Vec<Vec<f64>> = tokens
            .iter()
            .map(|t| t.iter().map(|v| *v as f64).collect())
            .collect();
        // LN1 via induced kernels; QKV from LN1-normalized tokens; attention
        // via induced max/full-out kernels (fast path). Real-scale evidence
        // for idea #19 induced kernels (~7 s release).
        let normed: Vec<Vec<f64>> = tokens64
            .iter()
            .map(|t| ln(t, &blk.ln1_w, &blk.ln1_b))
            .collect();
        let qkv: Vec<Vec<f64>> = normed
            .iter()
            .map(|t| lin(t, &blk.qkv_w, &blk.qkv_b, 3 * e))
            .collect();
        let max_expr = attention_max_expr(e, enc.cfg.heads);
        let out_expr = attention_full_out_expr(e, enc.cfg.heads, ntok);
        let mut attn0 = vec![0.0f64; e];
        for g in 0..e {
            let mut inp: Vec<f64> = vec![ntok as f64, 0.0, g as f64];
            for row in &qkv {
                inp.extend(row.iter().copied());
            }
            let m = max_expr.eval(&inp).unwrap();
            inp.push(m);
            attn0[g] = out_expr.eval(&inp).unwrap();
        }
        let proj = lin(&attn0, &blk.out_w, &blk.out_b, e);
        let resid: Vec<f64> = tokens64[0]
            .iter()
            .zip(&proj)
            .map(|(a, b)| a + b)
            .collect();
        let normed2 = ln(&resid, &blk.ln2_w, &blk.ln2_b);
        let up = lin(&normed2, &blk.up_w, &blk.up_b, enc.cfg.ffn);
        let act: Vec<f64> = up
            .iter()
            .map(|v| gelu_expr().eval(&[*v]).unwrap())
            .collect();
        let down = lin(&act, &blk.down_w, &blk.down_b, e);
        let mut max_diff = 0.0f64;
        for d in 0..e {
            let got = resid[d] + down[d];
            max_diff = max_diff.max((got - hand_cls[d]).abs());
        }
        assert!(
            max_diff < 5e-3,
            "block0 CLS max diff {max_diff} (tol 5e-3)"
        );
    }

    #[test]
    fn induced_full_forward_matches_hand_forward() {
        // Gated real-weights full forward (release profile): every math op
        // via induced kernels composed host-side stage by stage, mirroring
        // `JepaEncoder::forward` exactly (patch embed -> 12 blocks ->
        // final norm CLS). Run with MOSAIC_JEPA set; minutes-scale.
        let Some(enc) = load() else {
            eprintln!("skip: JEPA GGUF not found");
            return;
        };
        let eps = enc.cfg.ln_eps;
        assert!((eps - 1e-6).abs() < 1e-12, "elem kernel assumes eps=1e-6");
        let image = pseudo_image(0.0);
        let hand = enc.forward(&image);
        let (e, h, ffn) = (enc.cfg.embed, enc.cfg.heads, enc.cfg.ffn);
        let hd = e / h;
        let (s, p) = (enc.cfg.img, enc.cfg.patch);
        let grid = s / p;
        let ntok = grid * grid + 1;
        let ln = |t: &[f64], w: &[f32], b: &[f32]| -> Vec<f64> {
            let n = t.len();
            let mean = layernorm_mean_expr(n).eval(t).unwrap();
            let mut vi = t.to_vec();
            vi.push(mean);
            let var = layernorm_var_expr(n).eval(&vi).unwrap();
            (0..n)
                .map(|d| {
                    layernorm_elem_expr()
                        .eval(&[t[d], mean, var, w[d] as f64, b[d] as f64])
                        .unwrap()
                })
                .collect()
        };
        let lin = |t: &[f64], w: &[f32], b: &[f32], out_dim: usize| -> Vec<f64> {
            let expr = linear_elem_expr(t.len());
            (0..out_dim)
                .map(|o| {
                    let mut inp: Vec<f64> = t.to_vec();
                    inp.extend(
                        w[o * t.len()..o * t.len() + t.len()]
                            .iter()
                            .map(|v| *v as f64),
                    );
                    inp.push(b[o] as f64);
                    expr.eval(&inp).unwrap()
                })
                .collect()
        };
        // Patch embed (CLS = learned row + pos, host-copied).
        let pexpr = patch_embed_elem_expr(s, p, e);
        let mut tokens: Vec<Vec<f64>> =
            vec![(0..e).map(|d| enc.cls[d] as f64 + enc.pos[d] as f64).collect()];
        for ph in 0..grid {
            for pw in 0..grid {
                let j = 1 + ph * grid + pw;
                let row: Vec<f64> = (0..e)
                    .map(|o| {
                        let mut inp: Vec<f64> = image.iter().map(|v| *v as f64).collect();
                        inp.extend(enc.patch_w.iter().map(|v| *v as f64));
                        inp.extend(enc.patch_b.iter().map(|v| *v as f64));
                        inp.extend([ph as f64, pw as f64, o as f64, j as f64]);
                        inp.extend(enc.pos.iter().map(|v| *v as f64));
                        pexpr.eval(&inp).unwrap()
                    })
                    .collect();
                tokens.push(row);
            }
        }
        let score_expr = attention_score_expr(hd);
        let scale = 1.0 / (hd as f64).sqrt();
        for blk in &enc.blocks {
            let normed: Vec<Vec<f64>> = tokens
                .iter()
                .map(|t| ln(t, &blk.ln1_w, &blk.ln1_b))
                .collect();
            let qkv: Vec<Vec<f64>> = normed
                .iter()
                .map(|t| lin(t, &blk.qkv_w, &blk.qkv_b, 3 * e))
                .collect();
            // Scores per (i, head, j) via the score kernel.
            let mut scores = vec![vec![vec![0.0f64; ntok]; h]; ntok];
            for i in 0..ntok {
                for head in 0..h {
                    let off = head * hd;
                    for j in 0..ntok {
                        let mut inp: Vec<f64> = qkv[i][off..off + hd].to_vec();
                        inp.extend(qkv[j][e + off..e + off + hd].iter().copied());
                        inp.push(scale);
                        scores[i][head][j] = score_expr.eval(&inp).unwrap();
                    }
                }
            }
            let max_expr = attention_max_expr(e, h);
            let weight_expr = attention_weight_expr(ntok);
            let mut attn = vec![vec![0.0f64; e]; ntok];
            for head in 0..h {
                let off = head * hd;
                // V block for this head: tokens x hd (row-major).
                let v_block: Vec<f64> = qkv
                    .iter()
                    .flat_map(|row| row[2 * e + off..2 * e + off + hd].iter().copied())
                    .collect();
                let out_exprs: Vec<_> = (0..hd)
                    .map(|d| attention_out_expr(hd, d, ntok))
                    .collect();
                for i in 0..ntok {
                    let mut inp: Vec<f64> =
                        vec![ntok as f64, i as f64, (off) as f64];
                    inp.extend(qkv.iter().flatten().copied());
                    let m = max_expr.eval(&inp).unwrap();
                    let weights: Vec<f64> = (0..ntok)
                        .map(|j| {
                            let mut winp = scores[i][head].clone();
                            winp.extend([ntok as f64, j as f64, m]);
                            weight_expr.eval(&winp).unwrap()
                        })
                        .collect();
                    for d in 0..hd {
                        let mut oinp = weights.clone();
                        oinp.extend(v_block.iter().copied());
                        oinp.push(ntok as f64);
                        attn[i][off + d] = out_exprs[d].eval(&oinp).unwrap();
                    }
                }
            }
            for i in 0..ntok {
                let proj = lin(&attn[i], &blk.out_w, &blk.out_b, e);
                for d in 0..e {
                    tokens[i][d] += proj[d];
                }
            }
            let normed2: Vec<Vec<f64>> = tokens
                .iter()
                .map(|t| ln(t, &blk.ln2_w, &blk.ln2_b))
                .collect();
            for (i, t) in normed2.iter().enumerate() {
                let up = lin(t, &blk.up_w, &blk.up_b, ffn);
                let act: Vec<f64> = up
                    .iter()
                    .map(|v| gelu_expr().eval(&[*v]).unwrap())
                    .collect();
                let down = lin(&act, &blk.down_w, &blk.down_b, e);
                for d in 0..e {
                    tokens[i][d] += down[d];
                }
            }
        }
        let cls_final = ln(&tokens[0], &enc.norm_w, &enc.norm_b);
        let mut max_diff = 0.0f64;
        for d in 0..e {
            max_diff = max_diff.max((cls_final[d] - hand[d] as f64).abs());
        }
        assert!(
            max_diff < 5e-2,
            "full forward CLS max diff {max_diff} (tol 5e-2)"
        );
    }

    #[test]
    fn stream_block_cls_matches_hand_block() {
        // One full transformer block for the CLS token (i=0) over a
        // runtime-length raw token stream: ln1 (streaming ln_elem) ->
        // streaming attention (score/denom/numer inline) -> out-proj ->
        // residual -> ln2 -> FFN -> residual. All math via induced
        // kernels; host only moves data between stages.
        let (embed, heads, ffn, max_tokens) = (4usize, 2usize, 8usize, 5usize);
        let hd = embed / heads;
        let t_len = 3usize;
        let pseudo = |seed: f32, n: usize| -> Vec<f32> {
            (0..n).map(|i| ((i as f32 + seed) * 0.37).sin() * 0.45).collect()
        };
        let raw: Vec<Vec<f32>> = (0..t_len).map(|j| pseudo(40.0 + j as f32, embed)).collect();
        let ln1w = pseudo(45.0, embed);
        let ln1b = pseudo(46.0, embed);
        let ln2w = pseudo(47.0, embed);
        let ln2b = pseudo(48.0, embed);
        let qkvw = pseudo(49.0, 3 * embed * embed);
        let qkvb = pseudo(50.0, 3 * embed);
        let outw = pseudo(51.0, embed * embed);
        let outb = pseudo(52.0, embed);
        let ffn_w1 = pseudo(53.0, ffn * embed);
        let ffn_b1 = pseudo(54.0, ffn);
        let ffn_w2 = pseudo(55.0, embed * ffn);
        let ffn_b2 = pseudo(56.0, embed);

        // Hand reference block for CLS row 0.
        let normed: Vec<Vec<f32>> = raw
            .iter()
            .map(|t| layernorm(t, &ln1w, &ln1b, 1e-6))
            .collect();
        let qkv_h: Vec<Vec<f32>> = normed
            .iter()
            .map(|t| linear(t, &qkvw, &qkvb, 3 * embed))
            .collect();
        let attn_h = attention_heads(embed, heads, &normed, &qkv_h);
        let proj_h = linear(&attn_h[0], &outw, &outb, embed);
        let resid_h: Vec<f32> = raw[0]
            .iter()
            .zip(&proj_h)
            .map(|(a, b)| a + b)
            .collect();
        let n2_h = layernorm(&resid_h, &ln2w, &ln2b, 1e-6);
        let up_h = linear(&n2_h, &ffn_w1, &ffn_b1, ffn);
        let act_h: Vec<f32> = up_h.iter().map(|v| gelu_erf(*v)).collect();
        let down_h = linear(&act_h, &ffn_w2, &ffn_b2, embed);
        let hand_cls: Vec<f64> = resid_h
            .iter()
            .zip(&down_h)
            .map(|(a, b)| (a + b) as f64)
            .collect();

        // Streaming layout: [T, i, head, raw(M*E padded), lnw, lnb, qkvw, qkvb]
        let mut inp: Vec<f64> = vec![t_len as f64, 0.0, 0.0];
        for t in &raw {
            inp.extend(t.iter().map(|v| *v as f64));
        }
        while inp.len() < 3 + max_tokens * embed {
            inp.push(999.0);
        }
        inp.extend(ln1w.iter().map(|v| *v as f64));
        inp.extend(ln1b.iter().map(|v| *v as f64));
        inp.extend(qkvw.iter().map(|v| *v as f64));
        inp.extend(qkvb.iter().map(|v| *v as f64));
        let max_expr = stream_max_expr(embed, heads, max_tokens);
        let mut attn0 = vec![0.0f64; embed];
        for g in 0..embed {
            inp[2] = (g / hd) as f64;
            let m = max_expr.eval(&inp).unwrap();
            let mut inp_m = inp.clone();
            inp_m.push(m);
            attn0[g] =
                stream_attn_out_expr(embed, heads, max_tokens, g % hd)
                    .eval(&inp_m)
                    .unwrap();
        }
        // Out-projection + residual (linear_elem kernel).
        let lin = |t: &[f64], w: &[f32], b: &[f32], out_dim: usize| -> Vec<f64> {
            let expr = linear_elem_expr(t.len());
            (0..out_dim)
                .map(|o| {
                    let mut v: Vec<f64> = t.to_vec();
                    v.extend(w[o * t.len()..o * t.len() + t.len()].iter().map(|x| *x as f64));
                    v.push(b[o] as f64);
                    expr.eval(&v).unwrap()
                })
                .collect()
        };
        let proj = lin(&attn0, &outw, &outb, embed);
        let resid: Vec<f64> = raw[0]
            .iter()
            .map(|v| *v as f64)
            .zip(&proj)
            .map(|(a, b)| a + b)
            .collect();
        // ln2 via streaming ln_elem over the residual token (host layout:
        // [_, _, _, resid(E), ln2w, ln2b] with j=0, bases at 3/3+E/3+2E).
        let n2: Vec<f64> = (0..embed)
            .map(|d| {
                let mut v: Vec<f64> = vec![0.0, 0.0, 0.0];
                v.extend(resid.iter().copied());
                v.extend(ln2w.iter().map(|x| *x as f64));
                v.extend(ln2b.iter().map(|x| *x as f64));
                ln_elem(
                    crate::assimilate::Expr::Const(0.0),
                    crate::assimilate::Expr::Const(d as f64),
                    3,
                    3 + embed,
                    3 + 2 * embed,
                    embed,
                )
                .eval(&v)
                .unwrap()
            })
            .collect();
        // FFN via ffn_elem kernel, residual add.
        let mut finp: Vec<f64> = n2.clone();
        finp.extend(ffn_w1.iter().map(|v| *v as f64));
        finp.extend(ffn_b1.iter().map(|v| *v as f64));
        finp.extend(ffn_w2.iter().map(|v| *v as f64));
        finp.extend(ffn_b2.iter().map(|v| *v as f64));
        for d in 0..embed {
            let got = resid[d] + ffn_elem_expr(embed, ffn, d).eval(&finp).unwrap();
            assert!(
                (got - hand_cls[d]).abs() < 1e-4,
                "CLS block out[{d}]: {got} vs {}",
                hand_cls[d]
            );
        }
    }

    #[test]
    fn stream2_attn_matches_hand_attention() {
        // Cached streaming attention (idea #19): ln mean/var precomputed
        // into cache slots by the aggregation kernels; score/weight/sum
        // folds then read tokens by Index without recomputing LN.
        let (embed, heads, max_tokens) = (4usize, 2usize, 5usize);
        let hd = embed / heads;
        let t_len = 3usize;
        let pseudo = |seed: f32, n: usize| -> Vec<f32> {
            (0..n).map(|i| ((i as f32 + seed) * 0.37).sin() * 0.45).collect()
        };
        let raw: Vec<Vec<f32>> = (0..t_len).map(|j| pseudo(60.0 + j as f32, embed)).collect();
        let lnw = pseudo(65.0, embed);
        let lnb = pseudo(66.0, embed);
        let qkvw = pseudo(67.0, 3 * embed * embed);
        let qkvb = pseudo(68.0, 3 * embed);
        let i_q = 1usize;
        // Hand reference: ln -> qkv -> scores -> softmax -> weighted sum.
        let normed: Vec<Vec<f32>> = raw
            .iter()
            .map(|t| layernorm(t, &lnw, &lnb, 1e-6))
            .collect();
        let qkv_h: Vec<Vec<f32>> = normed
            .iter()
            .map(|t| linear(t, &qkvw, &qkvb, 3 * embed))
            .collect();
        let scale = 1.0f32 / (hd as f32).sqrt();
        let hand_out = |g: usize| -> f64 {
            let head = g / hd;
            let off = head * hd;
            let d = g % hd;
            let mut sc: Vec<f32> = qkv_h
                .iter()
                .map(|row| {
                    scale
                        * (0..hd)
                            .map(|dd| qkv_h[i_q][off + dd] * row[embed + off + dd])
                            .sum::<f32>()
                })
                .collect();
            softmax(&mut sc);
            (0..t_len).map(|j| (sc[j] * qkv_h[j][2 * embed + off + d]) as f64).sum()
        };
        // Cache slots via the aggregation kernels.
        let mut means = vec![999.0f64; max_tokens];
        let mut vars = vec![999.0f64; max_tokens];
        for (j, t) in raw.iter().enumerate() {
            let tf: Vec<f64> = t.iter().map(|v| *v as f64).collect();
            means[j] = layernorm_mean_expr(embed).eval(&tf).unwrap();
            let mut vi = tf.clone();
            vi.push(means[j]);
            vars[j] = layernorm_var_expr(embed).eval(&vi).unwrap();
        }
        let mut inp: Vec<f64> = vec![t_len as f64, i_q as f64, 0.0];
        for t in &raw {
            inp.extend(t.iter().map(|v| *v as f64));
        }
        while inp.len() < 3 + max_tokens * embed {
            inp.push(999.0);
        }
        inp.extend(means.iter().copied());
        inp.extend(vars.iter().copied());
        inp.extend(lnw.iter().map(|v| *v as f64));
        inp.extend(lnb.iter().map(|v| *v as f64));
        inp.extend(qkvw.iter().map(|v| *v as f64));
        inp.extend(qkvb.iter().map(|v| *v as f64));
        let max_expr = stream2_max_expr(embed, heads, max_tokens);
        for g in 0..embed {
            inp[2] = (g / hd) as f64;
            let m = max_expr.eval(&inp).unwrap();
            let mut inp_m = inp.clone();
            inp_m.push(m);
            let got = stream2_attn_out_expr(embed, heads, max_tokens, g % hd)
                .eval(&inp_m)
                .unwrap();
            assert!(
                (got - hand_out(g)).abs() < 1e-4,
                "attn out g={g}: {got} vs {}",
                hand_out(g)
            );
        }
    }

    #[test]
    fn stream_block_full_matches_hand_block() {
        // Idea #19 full orchestration: the host driver runs one full
        // transformer block (ln1 -> cached streaming attention -> out-proj
        // -> residual -> ln2 -> FFN -> residual) over a runtime-length
        // token stream, for ALL tokens and ALL dims, and matches the hand
        // reference block.
        let (embed, heads, ffn) = (4usize, 2usize, 8usize);
        let t_len = 4usize;
        let pseudo = |seed: f32, n: usize| -> Vec<f32> {
            (0..n).map(|i| ((i as f32 + seed) * 0.37).sin() * 0.45).collect()
        };
        let raw: Vec<Vec<f32>> = (0..t_len)
            .map(|j| pseudo(110.0 + j as f32, embed))
            .collect();
        let ln1w = pseudo(115.0, embed);
        let ln1b = pseudo(116.0, embed);
        let ln2w = pseudo(117.0, embed);
        let ln2b = pseudo(118.0, embed);
        let qkvw = pseudo(119.0, 3 * embed * embed);
        let qkvb = pseudo(120.0, 3 * embed);
        let outw = pseudo(121.0, embed * embed);
        let outb = pseudo(122.0, embed);
        let ffn_w1 = pseudo(123.0, ffn * embed);
        let ffn_b1 = pseudo(124.0, ffn);
        let ffn_w2 = pseudo(125.0, embed * ffn);
        let ffn_b2 = pseudo(126.0, embed);

        let eps = 1e-6f32;
        let to_f64 = |v: &[f32]| v.iter().map(|x| *x as f64).collect::<Vec<f64>>();

        // Hand reference block, all tokens (f32).
        let normed: Vec<Vec<f32>> = raw
            .iter()
            .map(|t| layernorm(t, &ln1w, &ln1b, eps))
            .collect();
        let qkv_h: Vec<Vec<f32>> = normed
            .iter()
            .map(|t| linear(t, &qkvw, &qkvb, 3 * embed))
            .collect();
        let attn_h: Vec<Vec<f32>> = attention_heads(embed, heads, &normed, &qkv_h);
        let mut hand: Vec<Vec<f32>> = (0..t_len).map(|i| attn_h[i].clone()).collect();
        for i in 0..t_len {
            let proj_h = linear(&attn_h[i], &outw, &outb, embed);
            let resid: Vec<f32> = raw[i]
                .iter()
                .zip(&proj_h)
                .map(|(a, b)| *a + b)
                .collect();
            let n2_h = layernorm(&resid, &ln2w, &ln2b, eps);
            let up_h = linear(&n2_h, &ffn_w1, &ffn_b1, ffn);
            let act_h: Vec<f32> = up_h.iter().map(|v| gelu_erf(*v)).collect();
            let down_h = linear(&act_h, &ffn_w2, &ffn_b2, embed);
            let hand_i: Vec<f32> = resid
                .iter()
                .zip(&down_h)
                .map(|(a, b)| *a + *b)
                .collect();
            hand[i] = hand_i;
        }
        let hand64: Vec<Vec<f64>> = hand
            .iter()
            .map(|row| row.iter().map(|x| *x as f64).collect())
            .collect();

        let tokens: Vec<Vec<f64>> = raw.iter().map(|t| to_f64(t)).collect();
        let got = stream_block_full(
            &tokens,
            heads,
            &to_f64(&ln1w),
            &to_f64(&ln1b),
            &to_f64(&ln2w),
            &to_f64(&ln2b),
            &to_f64(&qkvw),
            &to_f64(&qkvb),
            &to_f64(&outw),
            &to_f64(&outb),
            &to_f64(&ffn_w1),
            &to_f64(&ffn_b1),
            &to_f64(&ffn_w2),
            &to_f64(&ffn_b2),
        );
        assert_eq!(got.len(), t_len);
        let mut max_diff = 0.0f64;
        for i in 0..t_len {
            assert_eq!(got[i].len(), embed);
            for d in 0..embed {
                max_diff = max_diff.max((got[i][d] - hand64[i][d]).abs());
            }
        }
        assert!(
            max_diff < 1e-4,
            "full block max diff {max_diff} (tol 1e-4)"
        );
    }
}
