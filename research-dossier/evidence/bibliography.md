# Bibliography

Citations used in this dossier. arXiv ids were returned by the arXiv API during the
literature-review subagent's session; classics without arXiv ids are cited by author, title
and venue. Anything not machine-verified is marked.

## Closest prior art (novelty threats)

1. Ellis, K. et al. DreamCoder: Bootstrapping inductive program synthesis with wake-sleep library learning. PLDI 2021. arXiv:2006.08381.
2. Gulwani, S. Automating string processing in spreadsheets using input-output examples. POPL 2011.
3. Polozov, O., Gulwani, S. FlashMeta: A framework for inductive program synthesis. OOPSLA 2015.
4. Kwon, W. et al. Efficient memory management for large language model serving with PagedAttention. SOSP 2023. arXiv:2309.06180.
5. Zheng, L. et al. SGLang: Efficient execution of structured language model programs. NeurIPS 2024. arXiv:2312.07104.
6. Packer, C. et al. MemGPT: Towards LLMs as operating systems. arXiv:2310.08560, 2023.
7. Das, R. et al. Larimar: Large language models with episodic memory control. arXiv:2403.11901, 2024.
8. Chaplot, D. S. et al. Learning to explore using active neural SLAM. ICLR 2020. arXiv:2004.05155.
9. Wang, G. et al. Voyager: An open-ended embodied agent with large language models. arXiv:2305.16291, 2023.
10. Doyle, J. A truth maintenance system. Artificial Intelligence, 12(3), 1979.
11. Dung, P. M. On the acceptability of arguments and its fundamental role in nonmonotonic reasoning. Artificial Intelligence, 77, 1995.

## Program synthesis and induction

12. Solomonoff, R. A formal theory of inductive inference. Information and Control, 1964.
13. Rissanen, J. Modeling by shortest data description. Automatica, 14, 1978.
14. Albarghouthi, A., Gulwani, S., Kincaid, Z. Recursive program synthesis. CAV 2013.
15. Alur, R. et al. Syntax-guided synthesis. FMCAD 2013.
16. Feser, D., Chaudhuri, S., Dillig, I. Synthesizing data structure transformations from input-output examples. PLDI 2015.
17. Grand, G. et al. LILO: Learning interpretable libraries by compressing and documenting code. ICLR 2024. arXiv:2310.19791.

## Memory, storage, provenance

18. Torvalds, L. Git. 2005 (software).
19. Hickey, R. Datomic. 2012 (product documentation).
20. Green, T. J., Karvounarakis, G., Tannen, V. Provenance semirings. PODS 2007.
21. Merkle, R. A digital signature based on a conventional encryption function. CRYPTO 1987.
22. Okasaki, C. Purely Functional Data Structures. Cambridge University Press, 1999.
23. SQLite documentation. Write-ahead logging. LMDB documentation.

## KV memory and inference

24. Gim, I. et al. Prompt Cache: Modular attention reuse for low-latency inference. MLSys 2024. arXiv:2311.04934.
25. Yao, J. et al. CacheBlend: Fast LLM serving for RAG with cached knowledge fusion. EuroSys 2025. arXiv:2405.16444.
26. Sheng, Y. et al. FlexGen: High-throughput generative inference with a single GPU. ICML 2023. arXiv:2303.06865.
27. llama.cpp. Sequence state save/restore API (`llama_state_seq_get_data` / `llama_state_seq_set_data`). Local source is the authority for the exact names used.

## Epistemic and belief revision

28. de Kleer, J. An assumption-based TMS. Artificial Intelligence, 1986.
29. Alchourrón, C., Gärdenfors, P., Makinson, D. On the logic of theory change. Journal of Symbolic Logic, 50, 1985.

## Spatial, planning, world models

30. Kuipers, B. The spatial semantic hierarchy. Artificial Intelligence, 119, 2000.
31. Milford, M., Wyeth, G. Persistent navigation and mapping using a biologically inspired SLAM system (RatSLAM). IJRR, 2010.
32. Chaplot, D. S. et al. Neural topological SLAM for visual navigation. CVPR 2020. arXiv:2005.12256.
33. Yamauchi, B. A frontier-based approach for autonomous exploration. CIRA 1997.
34. Kaelbling, L., Littman, M., Cassandra, A. Planning and acting in partially observable stochastic domains. Artificial Intelligence, 101, 1998.
35. Silver, D., Veness, J. Monte-Carlo planning in large POMDPs. NeurIPS 2010.
36. Chevalier-Boisvert, M. et al. Minigrid & Miniworld. NeurIPS 2023. arXiv:2306.13831.
37. Ha, D., Schmidhuber, J. Recurrent world models facilitate policy evolution. NeurIPS 2018. arXiv:1803.10122.
38. Hafner, D. et al. Dream to control: Learning behaviors by latent imagination. ICLR 2020. arXiv:1912.01603.
39. Hafner, D. et al. Mastering diverse domains through world models. arXiv:2301.04104, 2023.
40. Schrittwieser, J. et al. Mastering Atari, Go, chess and shogi by planning with a learned model. Nature, 588, 2020.

## Continual learning, agent memory, cognitive architectures

41. McClelland, J., McNaughton, B., O'Reilly, R. Why there are complementary learning systems. Psychological Review, 1995.
42. Graves, A. et al. Hybrid computing using a neural network with dynamic external memory. Nature, 538, 2016.
43. Behrouz, A. et al. Titans: Learning to memorize at test time. arXiv:2501.00663, 2025.
44. Sun, Y. et al. Learning to (learn at test time). arXiv:2310.13807, 2023.
45. Park, J. S. et al. Generative agents. UIST 2023. arXiv:2304.03442.
46. Chhikara, P. et al. Mem0. arXiv:2504.19413, 2025.
47. Rasmussen, P. et al. Zep: A temporal knowledge graph architecture for agent memory. arXiv:2501.13956, 2025.
48. Gutiérrez, B. J. et al. HippoRAG. NeurIPS 2024. arXiv:2405.14831.
49. Sumers, T. et al. Cognitive architectures for language agents. TMLR 2024. arXiv:2309.02427.
50. Laird, J., Newell, A., Rosenbloom, P. SOAR: An architecture for general intelligence. Artificial Intelligence, 33, 1987.
51. Anderson, J. et al. An integrated theory of the mind. Psychological Review, 111, 2004.
52. Aamodt, A., Plaza, E. Case-based reasoning. AI Communications, 7, 1994.
53. Sutton, R., Precup, D., Singh, S. Between MDPs and semi-MDPs. Artificial Intelligence, 112, 1999.

## Representation learning

54. LeCun, Y. A path towards autonomous machine intelligence. OpenReview, 2022.
55. Assran, M. et al. Self-supervised learning from images with a joint-embedding predictive architecture. CVPR 2023. arXiv:2301.08243.
56. Bardes, A. et al. Revisiting feature prediction for learning visual representations from video. arXiv:2404.08471, 2024.
57. Locatello, F. et al. Object-centric learning with slot attention. NeurIPS 2020. arXiv:2006.15055.
58. Hinton, G., Vinyals, O., Dean, J. Distilling the knowledge in a neural network. NeurIPS workshop, 2015.

## Project documents (primary sources)

- `GOAL.md`, `docs/DECISIONS.md`, `docs/ARCHITECTURE.md`, `docs/LIMITATIONS.md`,
  `docs/STATUS.md`, `docs/BENCHMARKS.md`, `docs/MILESTONES.md`, `docs/SPATIAL-MEMORY.md`,
  `docs/LEARNER-DESIGN.md`, `docs/BELIEF-PLANNER.md`, `paper/PAPER.md`.
