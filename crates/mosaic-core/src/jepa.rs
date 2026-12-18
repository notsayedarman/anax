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
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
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
        let (e, h) = (self.cfg.embed, self.cfg.heads);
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

#[cfg(test)]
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
}
