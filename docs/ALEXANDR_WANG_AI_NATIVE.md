# Alexandr Wang 的 AI 原生思想研究

截至 2026-12-31，覆盖 Scale AI 至 Meta Superintelligence Labs 时期。本文把 AI Native 作为研究视角。Wang 在不同场合谈到数据、评测、智能体和组织，下文的统一定义和实践方案由本文归纳。

**一句话总结**　人决定什么值得做、做到什么程度才算好，智能体在给定权限内完成工作，团队把失败转化为下一轮可检验的改进。最终看用户能否做成过去做不到的事。[数据观](https://scale.com/blog/scale-ai-series-f) · [工作观](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) · [个人产品愿景](https://alexw.substack.com/p/why-were-building-muse)

最能串起他十年思路的是两个例子。2017 年，他刊载了 Cloudinary 的案例。压缩算法的客观分数再高，人眼也未必喜欢，客户于是让人逐对比较图片。2026 年，他回忆团队开发 Muse 时，把理想个人助手应有的行为和能力拆成一百多项，逐项设计评测，定期查薄弱项。两个团队都得先回答同一个问题，**怎样让系统看见用户真正关心的差别？** [Cloudinary 案例](https://scale.com/blog/scale-ai-on-image-compression) · [David Senra 访谈](https://www.davidsenra.com/episode/alexandr-wang/transcript)

## 一、从训练数据到真实结果

| 时期 | Wang 当时面对的问题 | 他给出的方向 |
| --- | --- | --- |
| 2017–2021 | 常规样本足够，遇到冰雪等少见场景仍会失败 | 把人类判断做成可重复的数据服务，补足缺失场景，再把标注延伸到模型开发和部署。[训练数据](https://scale.com/blog/series-c) · [冬季驾驶](https://scale.com/blog/open-source-dataset-for-wintry-conditions) · [模型生命周期](https://scale.com/blog/series-e) |
| 2022–2024 | 企业持有大量资料，通用模型却难以完成专业工作 | 找到少量高价值资料，补充专家用工具、遇错、改正的过程，解决私有数据与可审计性问题。[企业部署](https://scale.com/blog/scale-ceo-letter-donovan-egp) · [前沿数据](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) |
| 2025 | 能答对难题的模型，怎样承担一段具体工作 | 把重复工作整理成任务、必要资料和评分标准。人从逐步执行转向分派、协调和查错。[YC 原视频 19:33](https://www.youtube.com/watch?v=5noIKN8t69U&t=1173s) · [转录 37:56–41:21](https://videotobe.com/play/youtube/5noIKN8t69U) |
| 2026 | 多个智能体能并行，如何判断做得更好了 | 找到业务中可不断获得反馈的环节，为具体用户行为设计评测，让改进结果决定下一轮行动。[YC 26:51](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) · [联合访谈](https://cheekypint.transistor.fm/35/transcript) |
| 2026 个人产品 | 用户有愿望，却说不清需求或迟迟无法开始 | 帮用户澄清意图、制订计划、持续跟进，在需要批准时交回决定权。[Wang 署名文章](https://alexw.substack.com/p/why-were-building-muse) · [Meta 产品说明](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) |

## 二、六条值得迁移的判断

### 1. 先找有价值的结果，再挑技术

Wang 在 2024 年问企业客户，哪项 AI 改造重要到足以影响公司价值？他举出成本、客户体验及市场份额，也承认很多概念验证没有进入生产。到 2026 年，他把创业机会放在现有能力如何扩散到实际工作中。模型继续进步与企业尚未用好已有模型，可以同时成立。[a16z 17:05](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) · [YC 09:06](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier)

**应用推论**　让业务负责人写下一件愿意为之付费的结果。例如，客户的问题能在首次联系时解决，并且一周内无须重开。只统计生成了多少回复，很容易漏掉后续返工。

### 2. 最稀缺的数据往往在工作过程中

2024 年他列出算力、算法、数据三项基础，特别强调主动生产前沿数据。一份正确的终稿省略了专家查过什么、在哪一步碰壁、如何改正。企业能发挥优势的地方，恰好包含这些网上难以找到的过程。他也支持将合成数据与人的判断结合。[F 轮信](https://scale.com/blog/scale-ai-series-f) · [a16z 00:58](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/)

**应用推论**　获得授权后，保留可观察的输入、工具结果、修改前后差异、验收理由和最终结果。优先收集模型容易出错、专家又能判清对错的案例。先确认有使用权，再做脱敏和筛选。

### 3. 把一份工作写成可以验收的任务

他在 YC 用候选人简报举例。智能体查阅分散的材料，提炼关键信息，交给委员会决策。他把工作环境概括为三个问题。要完成什么？需要哪些资料？怎样判断完成得好？他还说，当时 Scale 内部很多流程用提示就能取得好结果，强化学习能进一步提高部分任务表现。[YC 原视频 39:54](https://www.youtube.com/watch?v=5noIKN8t69U&t=2394s) · [转录 40:30–41:21](https://videotobe.com/play/youtube/5noIKN8t69U)

**应用推论**　先试资料齐全、结果可核、错误可纠正的任务。失败时先查资料和验收条件，再决定是否值得训练模型。把起草、判断和执行分开授权。

### 4. 评测决定智能体会把什么越做越好

Wang 合著的 Humanity’s Last Exam 用高难度问题测量通用能力上限。到产品开发时，他又警告，追随公开榜单会把产品判断交给出题人。他在联合访谈里还提到比较训练所覆盖的任务与分布外任务的表现差距。两类测试分别回答模型能力到了哪里、自己的用户能否放心依赖它。[合著论文](https://labs.scale.com/papers/humanitys-last-exam) · [Cheeky Pint](https://cheekypint.transistor.fm/35/transcript) · [Muse 开发复盘](https://www.davidsenra.com/episode/alexandr-wang/transcript)

**应用推论**　分开看三种证据。固定案例防止旧错误复发，未见过的案例检验泛化，线上结果验证用户是否真的受益。智能体可以根据反馈重试，最终验收应保留独立证据，避免反复适应同一批题目。

### 5. 人的工作朝两个方向移动

一端是愿景和选择，决定什么工作值得交给 AI。另一端是系统设计，安排任务依赖、交接、检查和异常处理。Wang 鼓励年轻人亲手使用 AI 编程，同时坚持系统思维的重要性。他在 YC 还强调运行速度、可靠性和成本，三者决定同一流程能否反复运行。[TBPN 摘录](https://www.linkedin.com/posts/tbpn_metas-chief-ai-officer-alexandr-wang-shared-activity-7374461666308243457-9t2e) · [YC 16:36、20:01、24:06](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) · [2025 年访谈](https://videotobe.com/play/youtube/5noIKN8t69U)

组织上也有值得区分的地方。2024 年他要求领导者深入细节，并自述 Scale 在半年内将大部分团队转去做大模型数据。2026 年他讲到自己无法替代各领域专家，因而给研究人员更大自主权。**可以同时抓紧目标和验收，放开具体解法。** 这是从两段经历中提炼的管理建议。[DO TOO MUCH](https://alexw.substack.com/p/do-too-much) · [David Senra 访谈后半段](https://www.davidsenra.com/episode/alexandr-wang/transcript)

### 6. 个人智能体从澄清愿望开始

早在 2020 年，Wang 就写过客户表达需求时会压缩信息，导致执行者解决了错误的问题。2026 年他在 Muse 文章中写到，人甚至可能说不清自己想完成什么。两篇文章连起来看，个人助手的价值从帮人想清目标开始，延伸到把计划推进下去。[Information Compression](https://alexw.substack.com/p/information-compression) · [Why We’re Building Muse](https://alexw.substack.com/p/why-were-building-muse)

产品如何处理授权，可以参考 Meta 对发送邮件、购买和多个用户的助手协调日程的说明。这些是公司的设计描述，尚不足以证明每次执行都可靠。[Muse](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) · [Muse Network](https://about.fb.com/news/2026/12/muse-network-connect-your-muses-and-get-more-done-together/)

## 三、三处容易误读的观点

- **百人工程团队的说法有条件。** Wang 在 YC 描述的是 Meta 内部某些任务，前提是能设计合适的循环和评价指标。他没有在该段提供对照任务、成本、质量和时间数据。不能据此制定通用人效倍数或裁员目标。[YC 原视频 26:51](https://www.youtube.com/watch?v=sJ4VJWycX9M&t=1611s) · [文字稿](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier)
- **做小团队有资源前提。** 他看重团队推进速度，也在访谈中说明 Meta 已经提供了算力、基础设施和分发渠道。记者对内部信的转述提到 AI-native 人才，但没有给出通用的组织定义。[年度复盘](https://alexw.substack.com/p/what-i-learned-in-2023) · [访谈](https://www.davidsenra.com/episode/alexandr-wang/transcript) · [记者转述](https://www.linkedin.com/posts/meghanbobrowsky_meta-cuts-600-jobs-in-ai-division-activity-7386815528247447552-pFcw)
- **扩展个人能力是愿景，就业影响仍有争议。** 2026 年 12 月披露的夏季讨论中，Wang 探讨过 AI 经营企业胜过人类、经济权力向少数实验室集中的情景。他回应称当时受邀推演有争议的可能性，认为风险可以缓解。这里既不能承诺所有人都将受益，也不足以认定他预言了必然结局。[报道及本人回应](https://www.inquirer.com/news/nation-world/meta-ai-chief-private-speech-ai-replace-humans-alexandr-wang-zuckerberg-20261229.html) · [美联社跟进](https://apnews.com/article/3f0b8c36c831a234ffcac6d7232b4bb6)

## 四、把观点用于一项工程任务

以下是本文设计的试验，未在项目中运行。目标是让工程师拿到一份可以独立复现问题的报告，并减少往返确认。

| 环节 | 试验安排 |
| --- | --- |
| 建立基线 | 选取已获授权、去标识的历史缺陷，覆盖信息完整、信息不足和无法复现三类。隐藏最终修复与验收结论，留一组从未用于调试的样本。 |
| 交办 | 给智能体原始现象、允许使用的版本和测试环境。要求输出最短步骤、预期与实际差异、可核查证据。资料不足时只列出关键缺口。 |
| 执行与纠错 | 在隔离环境验证步骤。若证据不符，根据失败原因修订。达到时间或费用上限即停，由人决定下一步。 |
| 独立验收 | 由未参与生成的人在干净环境重跑，检查是否复现同一现象。将合理地报告证据不足与错误地声称已复现分开统计。 |
| 对照与改进 | 在同等任务难度和验收规则下比较人工、单次 AI、带反馈的 AI 三种方式。把已确认失败归入资料缺失、工具失败、判断错误或验收标准含糊，再针对原因改进。 |

主指标为独立复现成功率，分母取预先确认可复现的样本数。另看虚报成功数、人工复核时间及每份合格报告的总成本，成本计入失败尝试和人工。若速度提高却引入更多虚报，先修验收环节。增加并行智能体应有额外收益证据。

## 五、采集范围与可追溯索引

核对了[个人专栏归档](https://alexw.substack.com/archive)可见的 10 项和[Scale 作者页](https://scale.com/blog/author/alexandr-wang)可见的 17 项，另选 15 项访谈、研究、公开信、公司说明及报道，共 42 条记录。S08 只有目录信息。按条目计数，涉及同一事件的来源并非独立样本。资料以链接和中文摘要保存，未归档全文或影音。未能穷尽社交平台、未公开材料、已删除内容及所有影音。另有[同名研究者 Alex Wang](https://alexwang.ai/)的文章，已按履历排除。

**优先阅读**　用 [a16z](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) 理解数据问题，再看 [2025 YC](https://videotobe.com/play/youtube/5noIKN8t69U) 的简报实例和 [2026 YC](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) 的反馈机制，最后对照 [Wang 的 Muse 原文](https://alexw.substack.com/p/why-were-building-muse) 与 [产品复盘](https://www.davidsenra.com/episode/alexandr-wang/transcript)。

### 个人专栏

| 编号 | 时间与材料 | 内容与用途 |
| --- | --- | --- |
| P01 | [2020.11 创刊说明](https://alexw.substack.com/p/coming-soon) | 专栏定位，未用作独立论据。 |
| P02 | [2020.11 Hire people who give a shit](https://alexw.substack.com/p/hire) | 既重视工作本身，也重视所在组织要完成的事。 |
| P03 | [2020.12 Information Compression](https://alexw.substack.com/p/information-compression) | 人传递问题时容易丢失背景，客户提出的要求也可能偏离实际需要。 |
| P04 | [2021.07 Active vs. Lazy Thinking](https://alexw.substack.com/p/active-vs-lazy-thinking) | 把模糊判断改写成可证伪的假设，再找数据验证。 |
| P05 | [2021.11 Betting on Unknown Unknowns](https://alexw.substack.com/p/betting-on-unknown-unknowns) | 做长期判断要给尚未出现的发明留空间。 |
| P06 | [2022.05 Optimism Shapes Reality](https://alexw.substack.com/p/optimism-shapes-reality) | 回顾早期内部信，讨论怎样在扩张后保持行动速度。 |
| P07 | [2022.11 The AI War and How to Win It](https://alexw.substack.com/p/war) | 从美国战略竞争角度论证加快采用 AI，属于政策立场。 |
| P08 | [2024.01 What I Learned In 2023](https://alexw.substack.com/p/what-i-learned-in-2023) | 小团队的推进速度、聚焦、独立判断和钻研细节。 |
| P09 | [2024.10 DO TOO MUCH](https://alexw.substack.com/p/do-too-much) | 以 Scale 向大模型数据转型说明领导者如何改变资源分配。 |
| P10 | [2026.09 Why We’re Building Muse](https://alexw.substack.com/p/why-were-building-muse) | 从愿望难以表达、行动难以开始，推导出个人智能体的产品目标。 |

### Scale 作者目录

| 编号 | 时间与材料 | 内容与用途 |
| --- | --- | --- |
| S01 | [2017.01 自动驾驶训练数据](https://scale.com/blog/training-data-for-self-driving-cars-with-scale-api) | 客户的质量标准和成本共同约束标注流程。 |
| S02 | [2017.07 A 轮信](https://scale.com/blog/announcing-our-series-a-with-accel) | 把标注、转录、比较等人的判断做成开发者能调用的服务。 |
| S03 | [2017.08 Cloudinary 图像压缩](https://scale.com/blog/scale-ai-on-image-compression) | 客户用成对人评检查压缩质量，展示技术分数与人眼偏好的差异。 |
| S04 | [2018.06 工程团队](https://scale.com/blog/scale-engineering-team) | 人员介绍，作为组织背景。 |
| S05 | [2018.08 B 轮信](https://scale.com/blog/series-b) | 在当时的视觉任务中，标注数据已成为主要瓶颈。 |
| S06 | [2018.12 Ouster 合作](https://scale.com/blog/scale-ouster-partnership) | 统一传感器数据格式和标注流程，降低数据接入难度。 |
| S07 | [2019.03 nuScenes](https://scale.com/blog/nuscenes) | 讨论开放标注数据集的价值。 |
| S08 | [2019.04 工程、产品与设计团队](https://scale.com/blog/author/alexandr-wang) | 仅核到作者目录，正文未取到。链接指向目录，未用作论据。 |
| S09 | [2019.06 点云分割](https://scale.com/blog/point-cloud-segmentation) | 从单一标注扩展到传感器融合与分割。 |
| S10 | [2019.08 C 轮信](https://scale.com/blog/series-c) | 训练数据的获取、标注和验证影响模型改进速度。 |
| S11 | [2019.09 Forbes AI 50](https://scale.com/blog/forbes-ai-50) | 公司定位与入选公告，作背景。 |
| S12 | [2020.02 冬季驾驶数据集](https://scale.com/blog/open-source-dataset-for-wintry-conditions) | 用冰雪天气暴露普通场景数据的覆盖缺口。 |
| S13 | [2020.12 D 轮信](https://scale.com/blog/series-d) | 机器与人协作，向开发者提供可直接训练的数据。 |
| S14 | [2021.04 E 轮信](https://scale.com/blog/series-e) | 从单次标注走向模型全生命周期，举票据处理等实例。 |
| S15 | [2023.05 CEO 公开信](https://scale.com/blog/scale-ceo-letter-donovan-egp) | 企业私有数据、可审计性和部署环境成为产品要求。 |
| S16 | [2024.05 F 轮信](https://scale.com/blog/scale-ai-series-f) | 提出扩大数据供给、开拓新能力所需的数据、测量与评估三项原则。 |
| S17 | [2024.06 Meritocracy at Scale](https://scale.com/blog/meritocracy-at-scale) | 提出以岗位胜任力选人。这是管理主张，文中没有对照实验。 |

### 补充资料

| 编号 | 时间与材料 | 内容与用途 |
| --- | --- | --- |
| R01 | [2023 Accel 访谈提要](https://www.accel.com/podcast-episodes/scale-alexandr-wang) | 节目方说明录制于 2023 年 10 月。04:40 谈如何发现基础设施机会。 |
| R02 | [2023 参议院书面陈述](https://www.schumer.senate.gov/imo/media/doc/Alexandr%20Wang%20-%20Statement.pdf#page=6) | 本人陈述，第 6 页讨论部署前按风险安排测试和评估，原场景为公共部门。 |
| R03 | [2024 a16z 对谈](https://a16z.com/frontier-data-foundries-alex-wang-scale-ai/) | 主办方文字稿。00:58 前沿数据，17:05 企业采用，23:23 团队扩张。 |
| R04 | [2025 政策公开信](https://scale.com/blog/win-the-ai-war) | 作者页之外的署名信，涉及人才、机构准备、能源与安全。 |
| R05 | [2025 Humanity’s Last Exam](https://labs.scale.com/papers/humanitys-last-exam) | 合著研究。常见基准接近饱和后，如何继续区分模型能力。 |
| R06 | [2025 YC 访谈转录](https://videotobe.com/play/youtube/5noIKN8t69U) | 第三方转录。19:33 工作分工，37:56 内部流程，39:54 候选人简报，40:30 任务环境，41:03 提示与训练。 |
| R07 | [2025 TBPN 节目摘录](https://www.linkedin.com/posts/tbpn_metas-chief-ai-officer-alexandr-wang-shared-activity-7374461666308243457-9t2e) | 节目方发布的短摘，鼓励年轻人尽早亲手用 AI 编程。 |
| R08 | [2025 Meta 组织调整报道](https://www.linkedin.com/posts/meghanbobrowsky_meta-cuts-600-jobs-in-ai-division-activity-7386815528247447552-pFcw) | 记者 Meghan Bobrowsky 转述内部信，提到 AI-native 人才和缩短决策链。未取得完整内部信。 |
| R09 | [2026 YC Startup School](https://www.ycrootaccess.com/p/alexandr-wang-building-a-frontier) | 主办方文字稿。09:06 应用扩散，11:27 个人目标，16:36 成本，20:01 愿景，24:06 系统思维，26:51 智能体反馈。 |
| R10 | [2026 Meta 发布 Muse](https://about.fb.com/news/2026/09/introducing-muse-personal-ai-agent/) | 公司对后台执行和用户批准机制的说明。 |
| R11 | [2026 David Senra 访谈](https://www.davidsenra.com/episode/alexandr-wang/transcript) | 节目文字稿。检索 spreadsheet、TBD 可定位行为评测与团队管理。 |
| R12 | [2026 Cheeky Pint 联合访谈](https://cheekypint.transistor.fm/35/transcript) | 节目文字稿。检索 out-of-distribution 和 outsourcing，确认说话人为 Wang。 |
| R13 | [2026 Meta 发布 Muse Network](https://about.fb.com/news/2026/12/muse-network-connect-your-muses-and-get-more-done-together/) | 公司对跨用户协调和信息分享范围的说明。 |
| R14 | [2026 纽约时报报道转载](https://www.inquirer.com/news/nation-world/meta-ai-chief-private-speech-ai-replace-humans-alexandr-wang-zuckerberg-20261229.html) | Cade Metz 报道私下讨论中的替代与集中风险，并刊出 Wang 的回应。 |
| R15 | [2026 美联社后续报道](https://apnews.com/article/3f0b8c36c831a234ffcac6d7232b4bb6) | 记录他对情景讨论的解释。与上一条涉及同一事件。 |
