# 07 - Literature review

Method: 50 arXiv title queries (via the arXiv API) plus standard bibliographic knowledge for
pre-arXiv classics, run by a literature-review subagent. Every arXiv id below was returned by
the API in that session. This is a title-level survey, not a full-text systematic screen.
Absence of a hit is not evidence of absence. The project's related-work section in
`paper/PAPER.md` is much shorter than this and is marked by its author as incomplete.

## 1. Memory substrates and provenance

The Mind Image is a versioned binary store with typed records and a hash chain. Each piece has
a well-known ancestor:

- **Git** (Torvalds, 2005): content-addressed immutable objects, cheap branches and
  snapshots. Difference: Git stores untyped blobs and has no runtime semantics.
- **LMDB / SQLite WAL**: memory-mapped COW B-trees with MVCC readers, and an append-only
  write-ahead log with checkpointing. The journal protocol here is the same idea at file
  granularity.
- **Datomic** (Hickey, 2012): immutable datoms, history, speculative branches. The branch
  model is conceptually close; the domain is a database, not an AI runtime.
- **Provenance semirings** (Green, Karvounarakis, Tannen, PODS 2007): per-fact provenance
  annotations. The project's ledger is a coarse instance of the idea.

Implication: the container is a **new implementation of established storage ideas**, not a
new storage mechanism. That is a legitimate engineering contribution, but it is not a
research novelty claim.

## 2. Program synthesis and method induction

Closest area to "assimilation":

- **DreamCoder** (Ellis et al., PLDI 2021, arXiv:2006.08381) is the strongest prior-art
  threat: enumerative synthesis, MDL-driven compression and library growth. The project's
  difference is the target (a durable personal memory with commit/quarantine) rather than
  a corpus-level learned library, plus held-out admission; but the intellectual core is
  shared.
- **FlashFill** (Gulwani, POPL 2011) and **PROSE/FlashMeta** (Polozov & Gulwani, OOPSLA
  2015): example-driven string-transform synthesis over a small DSL. The text assimilation
  module is a minimal version of this.
- **Solomonoff (1964)** and **Rissanen (1978)**: shortest-program prior and MDL. The
  smallest-first ordering is a direct application.
- **Albarghouthi, Gulwani, Kincaid (CAV 2013)**: observational-equivalence pruning in
  recursive synthesis - exactly the pruning heuristic used here.
- **SyGuS** (Alur et al., FMCAD 2013): synthesis with a correctness specification; the
  held-out gate is a weaker statistical form of "verify before accepting".
- **Feser, Chaudhuri, Dillig (PLDI 2015)**: bottom-up enumeration with equivalence pruning.
- **LILO** (Grand et al., ICLR 2024, arXiv:2310.19791): LLM-guided compress-and-document
  library learning; a modern MDL library-growth variant.

Implication: assimilation is a **new combination**, not a new synthesis algorithm. The
defensible research angle is the admission policy (held-out gate with quarantine) and its
measured effect, not the search.

## 3. Answering after the source is gone

Effectively distillation without gradients: the method is a compressed artifact of the data
(compare Hinton, Vinyals & Dean 2015 for the classical framing). The project's contribution
is an executable symbolic artifact with provenance, which is a meaningful engineering
difference but not a new principle.

## 4. Routing, indexing, hierarchy

- **Prolog first-argument indexing** (Warren, Pereira & Pereira, 1977) and **Rete**
  (Forgy, 1982): dispatch on argument structure.
- **Term indexing** (Graf, *Term Indexing*, LNCS 1053, 1996): discrimination trees and
  fingerprint indexing.

The project's measured "hierarchy" effect is exactly arity filtering, and its own fair
baseline (a prebuilt arity index) matches it. The literature predicts this. The honest
research outcome is a **small negative**: hierarchical organization per se adds nothing
over indexing.

## 5. KV memory and branching

- **PagedAttention** (Kwon et al., SOSP 2023, arXiv:2309.06180): paged KV blocks with
  copy-on-write sharing and preemption.
- **SGLang / RadixAttention** (Zheng et al., NeurIPS 2024, arXiv:2312.07104): prefix-tree
  reuse across calls.
- **Prompt Cache** (Gim et al., MLSys 2024, arXiv:2311.04934): reusable attention states.
- **CacheBlend** (Yao et al., EuroSys 2025, arXiv:2405.16444): non-prefix KV reuse.
- **llama.cpp sequence state API**: bit-exact save/restore of a sequence's KV state, the
  primitive the Rust adapter wraps.

Implication: the branching bookkeeping is a **new combination**; the bit-exactness is an
upstream property. A research claim here would need a baseline comparison against vLLM or
SGLang and a capability they lack.

## 6. Epistemic ledgers

- **Truth Maintenance Systems** (Doyle, AI 1979; de Kleer, 1986): justified beliefs,
  retraction, dependency-directed backtracking.
- **AGM belief revision** (Alchourrón, Gärdenfors, Makinson, JSL 1985).
- **Argumentation frameworks** (Dung, AI 1995): attack/defence semantics with extensions.

The project stores claims and two-sided evidence but performs no inference over them. It is
a **record**, not a reasoner; the literature on the semantics is far ahead of the
implementation. Calling it an "epistemic ledger" is accurate as a data structure and
inflationary as a capability.

## 7. Spatial memory, planning and world models

- **Spatial Semantic Hierarchy** (Kuipers, AI 2000): allocentric metric map from local observations.
- **RatSLAM** (Milford & Wyeth, IJRR 2010): biologically inspired mapping.
- **Active Neural SLAM** (Chaplot et al., ICLR 2020, arXiv:2004.05155): egocentric views to an
  allocentric 2D map, then global/local policies. The closest system-level analogue.
- **Neural Topological SLAM** (Chaplot et al., CVPR 2020, arXiv:2005.12256).
- **Frontier exploration** (Yamauchi, CIRA 1997).
- **POMDP planning** (Kaelbling, Littman & Cassandra, AI 1998), **POMCP** (Silver & Veness, NeurIPS 2010).
- **MiniGrid** (Chevalier-Boisvert et al., NeurIPS 2023, arXiv:2306.13831): the benchmark.
- **World models**: Ha & Schmidhuber (NeurIPS 2018, arXiv:1803.10122), Dreamer (Hafner et al.,
  ICLR 2020, arXiv:1912.01603), DreamerV3 (arXiv:2301.04104), MuZero (Schrittwieser et al.,
  Nature 2020).

Implication: **new combination** at best. The persistent, inspectable Belief facet is the
only twist; no experiment yet shows it enables something episodic agents cannot do. The
project's own descriptor ablations find no gain for prediction.

## 8. Continual learning and agent memory without weight updates

- **Complementary Learning Systems** (McClelland, McNaughton & O'Reilly, Psych. Review 1995).
- **Differentiable Neural Computer** (Graves et al., Nature 2016).
- **Larimar** (Das et al., arXiv:2403.11901): episodic memory control at inference with
  single-shot edits, rollback and forgetting without fine-tuning. Very close in goal.
- **Titans** (Behrouz et al., arXiv:2501.00663), **TTT** (Sun et al., arXiv:2310.13807):
  test-time memory.
- **MemGPT** (Packer et al., arXiv:2310.08560) and **Mem0** (Chhikara et al., arXiv:2504.19413),
  **Zep** (Rasmussen et al., arXiv:2501.13956), **HippoRAG** (Gutiérrez et al., NeurIPS 2024,
  arXiv:2405.14831): agent memory layers.
- **Generative Agents** (Park et al., UIST 2023, arXiv:2304.03442).
- **Voyager** (Wang et al., arXiv:2305.16291): executable skill library grown by an agent with self-verification - the closest agent-side analogue of "methods over weights".
- **CoALA** (Sumers et al., TMLR 2024, arXiv:2309.02427): working/episodic/semantic/procedural memory taxonomy.
- **SOAR** (Laird, Newell & Rosenbloom, AI 1987), **ACT-R** (Anderson et al., Psych. Review 2004),
  **case-based reasoning** (Aamodt & Plaza, 1994), **options** (Sutton, Precup & Singh, AI 1999).

Implication: the memory taxonomy is standard and the symbolic substrate differs from the
vector-memory fashion, but no new learning principle is demonstrated. The project's own
learner results are negative.

## 9. JEPA and object-centric perception

**I-JEPA** (Assran et al., CVPR 2023, arXiv:2301.08243), **V-JEPA** (Bardes et al.,
arXiv:2404.08471), and LeCun's 2022 position paper motivate the organ framing; **Slot
Attention** (Locatello et al., NeurIPS 2020, arXiv:2006.15055) is the object-centric
reference. The repository only runs frozen encoders; there is no JEPA training objective.

## 10. What this means for the project

| Claim | Literature verdict |
|---|---|
| "A mind that stores verified methods in a checksummed image" | Engineering combination; every part has prior art |
| "Hierarchical organization reduces lookup" | Refuted as a distinct effect; arity indexing is textbook |
| "Branchable KV memory" | PagedAttention/SGLang already do it; the Rust adapter is new code |
| "Learning without weight updates" | Established family (Larimar, MemGPT, CLS); the project's learner is weaker than its references |
| "Epistemic memory" | Semantics known since TMS; implementation is a record only |
| "Spatial mind image" | Active Neural SLAM is the system-level analogue; the symbolic persistence is a small twist |

The one place the project could become genuinely research-shaped is a **controlled,
equal-bytes comparison of symbolic verified methods against other memory substrates**, with
several data families and seeds - and it already has a first probe of that.

## Bibliography (selected, verified arXiv ids)

- Albarghouthi, Gulwani, Kincaid. Recursive program synthesis. CAV 2013.
- Alur et al. Syntax-guided synthesis. FMCAD 2013.
- Alchourrón, Gärdenfors, Makinson. On the logic of theory change. J. Symbolic Logic, 1985.
- Assran et al. Self-supervised learning from images with a JEPA. arXiv:2301.08243, CVPR 2023.
- Bardes et al. Revisiting feature prediction for video. arXiv:2404.08471, 2024.
- Behrouz et al. Titans: learning to memorize at test time. arXiv:2501.00663, 2025.
- Chaplot et al. Learning to explore using active neural SLAM. arXiv:2004.05155, ICLR 2020.
- Chaplot et al. Neural topological SLAM. arXiv:2005.12256, CVPR 2020.
- Chevalier-Boisvert et al. Minigrid & Miniworld. arXiv:2306.13831, NeurIPS 2023.
- Chhikara et al. Mem0. arXiv:2504.19413, 2025.
- Das et al. Larimar: LLMs with episodic memory control. arXiv:2403.11901, 2024.
- de Kleer. An assumption-based TMS. Artificial Intelligence, 1986.
- Doyle. A truth maintenance system. Artificial Intelligence, 1979.
- Dung. On the acceptability of arguments. Artificial Intelligence, 1995.
- Ellis et al. DreamCoder. arXiv:2006.08381, PLDI 2021.
- Feser, Chaudhuri, Dillig. Synthesizing data structure transformations. PLDI 2015.
- Forgy. Rete. Artificial Intelligence, 1982.
- Gim et al. Prompt Cache. arXiv:2311.04934, MLSys 2024.
- Graf. Term Indexing. LNCS 1053, 1996.
- Grand et al. LILO. arXiv:2310.19791, ICLR 2024.
- Graves et al. Hybrid computing with dynamic external memory. Nature, 2016.
- Green, Karvounarakis, Tannen. Provenance semirings. PODS 2007.
- Gulwani. Automating string processing in spreadsheets. POPL 2011.
- Gutiérrez et al. HippoRAG. arXiv:2405.14831, NeurIPS 2024.
- Ha, Schmidhuber. Recurrent world models. arXiv:1803.10122, NeurIPS 2018.
- Hafner et al. Dream to control. arXiv:1912.01603, ICLR 2020.
- Hafner et al. Mastering diverse domains through world models. arXiv:2301.04104, 2023.
- Hinton, Vinyals, Dean. Distilling the knowledge in a neural network. 2015.
- Kaelbling, Littman, Cassandra. Planning and acting in POMDPs. Artificial Intelligence, 1998.
- Kuipers. The spatial semantic hierarchy. Artificial Intelligence, 2000.
- Kwon et al. PagedAttention. arXiv:2309.06180, SOSP 2023.
- Laird, Newell, Rosenbloom. SOAR. Artificial Intelligence, 1987.
- LeCun. A path towards autonomous machine intelligence. 2022.
- Locatello et al. Slot Attention. arXiv:2006.15055, NeurIPS 2020.
- McClelland, McNaughton, O'Reilly. Complementary learning systems. Psych. Review, 1995.
- Milford, Wyeth. RatSLAM. IJRR, 2010.
- Okasaki. Purely Functional Data Structures. CUP, 1999.
- Packer et al. MemGPT. arXiv:2310.08560, 2023.
- Park et al. Generative agents. arXiv:2304.03442, UIST 2023.
- Polozov, Gulwani. FlashMeta. OOPSLA 2015.
- Rasmussen et al. Zep. arXiv:2501.13956, 2025.
- Rissanen. Modeling by shortest data description. Automatica, 1978.
- Schrittwieser et al. MuZero. Nature, 2020.
- Silver, Veness. Monte-Carlo planning in large POMDPs. NeurIPS 2010.
- Solomonoff. A formal theory of inductive inference. Information and Control, 1964.
- Sumers et al. Cognitive architectures for language agents. arXiv:2309.02427, TMLR 2024.
- Sun et al. Learning to (learn at test time). arXiv:2310.13807, 2023.
- Sutton, Precup, Singh. Between MDPs and semi-MDPs. Artificial Intelligence, 1999.
- Wang et al. Voyager. arXiv:2305.16291, 2023.
- Warren, Pereira, Pereira. Prolog. 1977.
- Yamauchi. Frontier-based exploration. CIRA 1997.
- Yao et al. CacheBlend. arXiv:2405.16444, EuroSys 2025.
- Zheng et al. SGLang. arXiv:2312.07104, NeurIPS 2024.

Uncertain or unverified in the survey: Letta's separate publications, and the exact current llama.cpp state API names (the repository's shim is the source of truth for what is used here).
