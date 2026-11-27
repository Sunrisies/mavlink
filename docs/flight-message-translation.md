# 飞控消息中文显示

运行时词典：`src/utils/flightMessages.ts`。只翻译明确匹配的模板，不生成故障处置建议，不修改告警级别。
匹配顺序：前缀包装、模板精确匹配、保留原文。模板变量按原样输出，不修改专业名称、数值和单位。
面板默认显示中文，支持展开原文；未知消息标注暂无译文。

源码基线：ArduPilot `1511f27194f1dcc3728270883047bdf022b3fd53`。
`scripts/extract-flight-messages.py` 从 15 个选定源文件提取消息，保存到 `src/data/flight-message-inventory.json`，包含模板、路径和行号。
清单是维护资料，不打包进运行时。当前提取 172 条记录，不代表全仓库或所有固件的完整消息集；重复模板和纯动态消息仍可能需要进一步分析。

维护步骤：
1. 升级固件后，修改提取脚本的 COMMIT；按需要扩充 FILES 范围，运行 `python scripts/extract-flight-messages.py`。
2. 根据源码上下文翻译新模板，在词典添加对应项，保留 printf 占位符及其顺序。
3. 为变量、前缀和未知消息回退补充测试。
4. 用面板“导出未翻译消息”收集现场实例，核对后补入词典。

未知消息按数值归并，最多保留 300 个模板。保存在浏览器 localStorage，不自动上传，不调用在线翻译；存储不可用时仍保留当前会话数据。导出包含原文示例、次数和最后出现时间。

验证命令：`node --experimental-strip-types --test tests/alerts.test.mjs tests/flightMessages.test.mjs`；项目 build:tsc。
