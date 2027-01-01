# Alexandr Wang on AI-native work

This review covers Wang's work from Scale AI through Meta Superintelligence Labs as of 2026-12-31. It uses “AI native” as a lens. Wang discussed data, evaluation, agents and organizations on different occasions. The common definition and practical proposals below are the author's synthesis.

**In brief** — People decide which work matters and how good the result must be. Agents work within their permissions. Teams turn failures into improvements they can test in the next round. The ultimate question is whether users can now do something they could not do before. [Data](https://scale.com/blog/scale-ai-series-f) · [Work](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) · [Personal product vision](https://alexw.substack.com/p/why-were-building-muse)

Two examples connect a decade of his thinking. In 2017, Wang published a Cloudinary case study. Even a high objective score for image compression could leave viewers dissatisfied, so the customer asked people to compare images in pairs. In 2026, Wang recalled how the Muse team broke the ideal personal assistant's behavior and capabilities into more than a hundred items, designed evaluations for each and regularly reviewed weaknesses. Both teams first had to answer the same question. **How can the system detect differences that actually matter to users?** [Cloudinary case study](https://scale.com/blog/scale-ai-on-image-compression) · [David Senra interview](https://www.davidsenra.com/episode/alexandr-wang/transcript)

## 1. From training data to real outcomes

| Period | Problem Wang faced | Approach he proposed |
| --- | --- | --- |
| 2017–2021 | Plenty of routine examples still left failures in rare conditions such as ice and snow. | Make human judgment available as a repeatable data service, fill gaps in coverage and extend labeling into model development and deployment. [Training data](https://scale.com/blog/series-c) · [Winter driving](https://scale.com/blog/open-source-dataset-for-wintry-conditions) · [Model lifecycle](https://scale.com/blog/series-e) |
| 2022–2024 | Enterprises held extensive records, yet general models struggled with specialist work. | Identify a small set of high-value materials and capture how experts use tools, encounter errors and correct them. Address private data and auditability. [Enterprise deployment](https://scale.com/blog/scale-ceo-letter-donovan-egp) · [Frontier data](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) |
| 2025 | How can a model that answers difficult questions take on a specific piece of work? | Organize recurring work into tasks, required materials and scoring criteria. People shift from executing each step to delegating, coordinating and checking errors. [Original YC video 19:33](https://www.youtube.com/watch?v=5noIKN8t69U&t=1173s) · [Transcript 37:56–41:21](https://videotobe.com/play/youtube/5noIKN8t69U) |
| 2026 | When multiple agents can work in parallel, how do we tell whether they are improving? | Find operations that generate repeated feedback, evaluate specific user behaviors and use the results to decide what to do next. [YC 26:51](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) · [Joint interview](https://cheekypint.transistor.fm/35/transcript) |
| 2026 personal products | Users have goals they struggle to articulate or act on. | Help users clarify intent, make plans and follow through. Return decisions to users when approval is needed. [Wang's article](https://alexw.substack.com/p/why-were-building-muse) · [Meta product description](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) |

## 2. Six ideas worth applying elsewhere

### 1. Identify a valuable outcome before choosing technology

In 2024, Wang asked enterprise customers which AI project could materially affect their company's value. He cited costs, customer experience and market share and acknowledged that many proofs of concept never reached production. By 2026, he saw opportunities for startups in bringing existing capabilities into everyday work. Models can keep improving while enterprises still underuse the ones they have. [a16z 17:05](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) · [YC 09:06](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier)

**Practical implication** — Ask the business owner to describe an outcome worth paying for. For example, resolve a customer's problem on first contact without reopening the case within a week. Counting generated replies alone can hide subsequent rework.

### 2. The scarcest data often comes from the work itself

In 2024, he identified compute, algorithms and data as three foundations and emphasized actively creating frontier data. A correct final draft omits what experts checked, where they got stuck and how they recovered. These details are scarce online and can give enterprises an advantage. He also supported combining synthetic data with human judgment. [Series F letter](https://scale.com/blog/scale-ai-series-f) · [a16z 00:58](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/)

**Practical implication** — With authorization, retain observable inputs, tool results, before-and-after differences, acceptance reasons and final outcomes. Prioritize cases where models often err and experts can clearly judge correctness. Confirm usage rights before de-identifying and screening the data.

### 3. Define work as a task with acceptance criteria

At YC, he used a candidate briefing as an example. An agent reviews scattered materials and distills key information for a committee to make a decision. He framed the work environment around three questions. What needs to be done? What materials are needed? How do we judge a good result? He also said that prompts alone worked well for many internal Scale workflows at the time and that reinforcement learning could improve some tasks further. [Original YC video 39:54](https://www.youtube.com/watch?v=5noIKN8t69U&t=2394s) · [Transcript 40:30–41:21](https://videotobe.com/play/youtube/5noIKN8t69U)

**Practical implication** — Start with tasks that have complete materials, verifiable results and recoverable errors. When a task fails, check the materials and acceptance criteria before deciding whether training is worthwhile. Authorize drafting, judgment and execution separately.

### 4. Evaluations shape what agents improve

Humanity’s Last Exam, which Wang coauthored, uses difficult questions to probe the upper bounds of general capability. In product development, he warned that following public leaderboards hands product judgment to benchmark authors. In a joint interview he also discussed comparing tasks covered by training with out-of-distribution tasks. These tests address two questions. How capable is the model, and can your own users depend on it? [Coauthored paper](https://labs.scale.com/papers/humanitys-last-exam) · [Cheeky Pint](https://cheekypint.transistor.fm/35/transcript) · [Muse development retrospective](https://www.davidsenra.com/episode/alexandr-wang/transcript)

**Practical implication** — Separate three kinds of evidence. Fixed cases catch recurring errors, unseen cases test generalization and live outcomes show whether users benefit. Agents can retry with feedback. Reserve independent evidence for final acceptance to avoid repeated adaptation to the same questions.

### 5. Human work moves in two directions

One direction is vision and selection, deciding which work to delegate to AI. The other is systems design, arranging dependencies, handoffs, checks and exception handling. Wang encouraged young people to use AI coding tools firsthand and stressed systems thinking. At YC he also emphasized speed, reliability and cost, which determine whether the same process can run repeatedly. [TBPN excerpt](https://www.linkedin.com/posts/tbpn_metas-chief-ai-officer-alexandr-wang-shared-activity-7374461666308243457-9t2e) · [YC 16:36, 20:01, 24:06](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) · [2025 interview](https://videotobe.com/play/youtube/5noIKN8t69U)

His organizational advice also varies by context. In 2024, he urged leaders to examine details and described moving most Scale teams to large-model data within six months. In 2026, he explained that he could not replace specialists in every field and gave researchers greater autonomy. A management lesson from both experiences is to **hold goals and acceptance criteria firm while giving people freedom to choose solutions.** [DO TOO MUCH](https://alexw.substack.com/p/do-too-much) · [Second half of the David Senra interview](https://www.davidsenra.com/episode/alexandr-wang/transcript)

### 6. Personal agents start by clarifying what people want

As early as 2020, Wang wrote that customers compress information when stating their needs, leading others to solve the wrong problem. In his 2026 Muse article, he wrote that people may struggle to articulate what they want to accomplish at all. Read together, these pieces suggest that the value of a personal assistant begins with clarifying goals and extends to following through on a plan. [Information Compression](https://alexw.substack.com/p/information-compression) · [Why We’re Building Muse](https://alexw.substack.com/p/why-were-building-muse)

Meta describes how authorization works for sending emails, making purchases and coordinating schedules through different users' assistants. These company design descriptions do not establish reliable execution in every case. [Muse](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) · [Muse Network](https://about.fb.com/news/2026/12/muse-network-connect-your-muses-and-get-more-done-together/)

## 3. Three points that are easy to misread

- **The comparison with a hundred engineers was conditional.** At YC, Wang described certain internal Meta tasks where suitable loops and evaluation metrics could be designed. That segment supplied no controlled comparison of tasks, cost, quality or time. It cannot support a general productivity multiplier or staffing reduction target. [Original YC video 26:51](https://www.youtube.com/watch?v=sJ4VJWycX9M&t=1611s) · [Transcript](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier)
- **Small teams depend on resources.** He valued speed and explained in interviews that Meta already provided compute, infrastructure and distribution. A reporter's account of an internal memo mentioned AI-native talent without defining a universal organizational model. [Annual review](https://alexw.substack.com/p/what-i-learned-in-2023) · [Interview](https://www.davidsenra.com/episode/alexandr-wang/transcript) · [Reporter’s account](https://www.linkedin.com/posts/meghanbobrowsky_meta-cuts-600-jobs-in-ai-division-activity-7386815528247447552-pFcw)
- **Expanding individual capability is a vision. Employment effects remain disputed.** In a summer discussion reported in December 2026, Wang explored scenarios where AI runs companies better than humans and economic power concentrates in a few labs. He responded that he had been asked to explore controversial possibilities and believed the risks could be mitigated. This evidence cannot promise benefits for everyone or establish that he predicted an inevitable outcome. [Report and response](https://www.inquirer.com/news/nation-world/meta-ai-chief-private-speech-ai-replace-humans-alexandr-wang-zuckerberg-20261229.html) · [Associated Press follow-up](https://apnews.com/article/3f0b8c36c831a234ffcac6d7232b4bb6)

## 4. Applying the ideas to an engineering task

The following experiment is a proposal developed for this review. It has not run in the project. The goal is to give engineers a report they can use to reproduce an issue independently with fewer clarification requests.

| Stage | Experimental design |
| --- | --- |
| Establish a baseline | Select authorized, de-identified historical defects with complete information, missing information and irreproducible behavior. Hide final fixes and acceptance decisions. Reserve a set never used for debugging. |
| Assign the task | Give the agent the original symptoms, permitted versions and test environment. Request minimal steps, expected versus actual behavior and verifiable evidence. If information is insufficient, list only critical gaps. |
| Execute and correct | Verify the steps in isolation. If evidence conflicts, revise based on the cause of failure. Stop at the time or cost limit and let a person decide what to do next. |
| Verify independently | Have someone uninvolved in generation rerun the steps in a clean environment and check for the same symptoms. Count justified reports of insufficient evidence separately from false claims of reproduction. |
| Compare and improve | Match task difficulty and acceptance rules across human work, a single AI attempt and AI with feedback. Classify confirmed failures as missing materials, tool failures, judgment errors or unclear acceptance criteria. Address the specific cause. |

The primary metric is the independent reproduction rate among cases confirmed in advance to be reproducible. Also track false success claims, human review time and total cost per accepted report, including failed attempts and human labor. If speed improves but false claims rise, fix acceptance first. Adding parallel agents requires evidence of additional benefit.

## 5. Coverage and source index

The review checked 10 entries visible in the [personal archive](https://alexw.substack.com/archive) and 17 on the [Scale author page](https://scale.com/blog/author/alexandr-wang), then selected 15 more interviews, research papers, open letters, company statements and reports for 42 records in total. S08 has catalog information only. Counts refer to entries, and sources covering the same event are not independent samples. The original collection retained links and Chinese summaries without archiving full texts, audio or video. Coverage of social platforms, unpublished materials, deleted content and recordings is incomplete. Works by [another researcher named Alex Wang](https://alexwang.ai/) were excluded based on his professional history.

**Suggested reading order** — Start with [a16z](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) on data, then the briefing example at [YC in 2025](https://videotobe.com/play/youtube/5noIKN8t69U) and the feedback mechanism at [YC in 2026](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier). Finally compare [Wang's Muse article](https://alexw.substack.com/p/why-were-building-muse) with the [product retrospective](https://www.davidsenra.com/episode/alexandr-wang/transcript).

### Personal blog

| ID | Date and source | Content and use |
| --- | --- | --- |
| P01 | [2020.11 Launch note](https://alexw.substack.com/p/coming-soon) | Introduces the blog. Used for context only. |
| P02 | [2020.11 Hire people who give a shit](https://alexw.substack.com/p/hire) | Care about both the work and what the organization aims to achieve. |
| P03 | [2020.12 Information Compression](https://alexw.substack.com/p/information-compression) | Context gets lost when people relay problems, and customer requests may diverge from their actual needs. |
| P04 | [2021.07 Active vs. Lazy Thinking](https://alexw.substack.com/p/active-vs-lazy-thinking) | Turn vague judgments into falsifiable hypotheses and test them with data. |
| P05 | [2021.11 Betting on Unknown Unknowns](https://alexw.substack.com/p/betting-on-unknown-unknowns) | Leave room for inventions that do not yet exist when making long-term judgments. |
| P06 | [2022.05 Optimism Shapes Reality](https://alexw.substack.com/p/optimism-shapes-reality) | Revisits an early internal letter about maintaining speed as an organization grows. |
| P07 | [2022.11 The AI War and How to Win It](https://alexw.substack.com/p/war) | A policy argument for faster AI adoption from the perspective of US strategic competition. |
| P08 | [2024.01 What I Learned In 2023](https://alexw.substack.com/p/what-i-learned-in-2023) | Small-team speed, focus, independent judgment and attention to detail. |
| P09 | [2024.10 DO TOO MUCH](https://alexw.substack.com/p/do-too-much) | Uses Scale's shift to large-model data to illustrate how leaders reallocate resources. |
| P10 | [2026.09 Why We’re Building Muse](https://alexw.substack.com/p/why-were-building-muse) | Derives personal agent goals from the difficulty of articulating desires and getting started. |

### Scale author catalog

| ID | Date and source | Content and use |
| --- | --- | --- |
| S01 | [2017.01 Training data for autonomous driving](https://scale.com/blog/training-data-for-self-driving-cars-with-scale-api) | Customer quality standards and cost jointly constrain labeling. |
| S02 | [2017.07 Series A letter](https://scale.com/blog/announcing-our-series-a-with-accel) | Offers human judgments such as labeling, transcription and comparison as services developers can call. |
| S03 | [2017.08 Cloudinary image compression](https://scale.com/blog/scale-ai-on-image-compression) | The customer used pairwise human comparisons to assess compression quality, revealing differences between technical scores and visual preferences. |
| S04 | [2018.06 Engineering team](https://scale.com/blog/scale-engineering-team) | Staff profiles for organizational context. |
| S05 | [2018.08 Series B letter](https://scale.com/blog/series-b) | Labeled data had become a major constraint in vision tasks at the time. |
| S06 | [2018.12 Ouster partnership](https://scale.com/blog/scale-ouster-partnership) | Standardizes sensor data formats and labeling workflows to simplify integration. |
| S07 | [2019.03 nuScenes](https://scale.com/blog/nuscenes) | Discusses the value of open labeled datasets. |
| S08 | [2019.04 Engineering, product and design teams](https://scale.com/blog/author/alexandr-wang) | Only the author catalog was available. The link points to the catalog. Excluded as evidence. |
| S09 | [2019.06 Point cloud segmentation](https://scale.com/blog/point-cloud-segmentation) | Extends individual labeling tasks to sensor fusion and segmentation. |
| S10 | [2019.08 Series C letter](https://scale.com/blog/series-c) | Acquiring, labeling and verifying training data affect the pace of model improvement. |
| S11 | [2019.09 Forbes AI 50](https://scale.com/blog/forbes-ai-50) | Company positioning and selection announcement for context. |
| S12 | [2020.02 Winter driving dataset](https://scale.com/blog/open-source-dataset-for-wintry-conditions) | Ice and snow expose gaps in ordinary driving data. |
| S13 | [2020.12 Series D letter](https://scale.com/blog/series-d) | Machines and people work together to provide developers with training-ready data. |
| S14 | [2021.04 Series E letter](https://scale.com/blog/series-e) | Extends individual labeling jobs across the model lifecycle, with examples including document processing. |
| S15 | [2023.05 CEO open letter](https://scale.com/blog/scale-ceo-letter-donovan-egp) | Private enterprise data, auditability and deployment environments become product requirements. |
| S16 | [2024.05 Series F letter](https://scale.com/blog/scale-ai-series-f) | Three principles cover expanding data supply, creating data for new capabilities, and measurement and evaluation. |
| S17 | [2024.06 Meritocracy at Scale](https://scale.com/blog/meritocracy-at-scale) | Advocates hiring for job competence. A management position without a controlled experiment. |

### Additional sources

| ID | Date and source | Content and use |
| --- | --- | --- |
| R01 | [2023 Accel interview notes](https://www.accel.com/podcast-episodes/scale-alexandr-wang) | The producer dates the recording to October 2023. At 04:40, Wang discusses spotting infrastructure opportunities. |
| R02 | [2023 written Senate testimony](https://www.schumer.senate.gov/imo/media/doc/Alexandr%20Wang%20-%20Statement.pdf#page=6) | Wang discusses risk-based testing and evaluation before deployment on page 6 in a public-sector context. |
| R03 | [2024 a16z conversation](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) | Host transcript. Frontier data at 00:58, enterprise adoption at 17:05 and team growth at 23:23. |
| R04 | [2025 open policy letter](https://scale.com/blog/win-the-ai-war) | A signed letter outside the author catalog covering talent, institutional readiness, energy and security. |
| R05 | [2025 Humanity’s Last Exam](https://labs.scale.com/papers/humanitys-last-exam) | Coauthored research on distinguishing model capabilities as common benchmarks approach saturation. |
| R06 | [2025 YC interview transcript](https://videotobe.com/play/youtube/5noIKN8t69U) | Third-party transcript. Division of work at 19:33, internal workflows at 37:56, candidate briefing at 39:54, task environment at 40:30 and prompting and training at 41:03. |
| R07 | [2025 TBPN excerpt](https://www.linkedin.com/posts/tbpn_metas-chief-ai-officer-alexandr-wang-shared-activity-7374461666308243457-9t2e) | A short clip from the show encouraging young people to start coding with AI firsthand. |
| R08 | [2025 coverage of Meta's reorganization](https://www.linkedin.com/posts/meghanbobrowsky_meta-cuts-600-jobs-in-ai-division-activity-7386815528247447552-pFcw) | Reporter Meghan Bobrowsky describes an internal memo mentioning AI-native talent and shorter decision chains. The complete memo was unavailable. |
| R09 | [2026 YC Startup School](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) | Host transcript. Adoption at 09:06, personal goals at 11:27, cost at 16:36, vision at 20:01, systems thinking at 24:06 and agent feedback at 26:51. |
| R10 | [2026 Meta announcement of Muse](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) | Company description of background execution and user approval. |
| R11 | [2026 David Senra interview](https://www.davidsenra.com/episode/alexandr-wang/transcript) | Show transcript. Search for “spreadsheet” and “TBD” to locate behavioral evaluations and team management. |
| R12 | [2026 Cheeky Pint joint interview](https://cheekypint.transistor.fm/35/transcript) | Show transcript. Search for “out-of-distribution” and “outsourcing” and verify that Wang is speaking. |
| R13 | [2026 Meta announcement of Muse Network](https://about.fb.com/news/2026/12/muse-network-connect-your-muses-and-get-more-done-together/) | Company description of coordination between users and limits on information sharing. |
| R14 | [2026 syndicated New York Times report](https://www.inquirer.com/news/nation-world/meta-ai-chief-private-speech-ai-replace-humans-alexandr-wang-zuckerberg-20261229.html) | Cade Metz reports on displacement and concentration risks discussed in private and includes Wang's response. |
| R15 | [2026 Associated Press follow-up](https://apnews.com/article/3f0b8c36c831a234ffcac6d7232b4bb6) | Records his explanation of the scenario discussion. Covers the same event as the previous entry. |
