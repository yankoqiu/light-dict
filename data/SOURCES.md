# 词库及发音资源

仓库自带的 `sample.csv` 和 `tests/fixtures` 为本项目编写的小样本，随程序内置。示例不保证覆盖所有地区的读音。英美拼写对照为手工整理，系统语音来自本机，按地区匹配，缺失时不替换。

## 离线语音

可选的 [Kokoro v1.0 INT8 数据包](https://github.com/yankoqiu/light-dict-data/releases/tag/voices-v1.0) 由 [构建脚本](https://github.com/yankoqiu/light-dict-data/blob/main/scripts/voices.ps1) 从 sherpa-onnx 发布的多语言版提取。包内保留模型说明和 Apache 2.0 许可，见[模型清单](voices.json)。应用只使用美式 Heart、Michael，英式 Emma、George 和普通话晓晓、云希。

点击下载时，还会从上游获取 [eSpeak NG 发音规则](https://github.com/k2-fsa/sherpa-onnx/releases/tag/tts-models) 和对应平台的 [sherpa-onnx v1.13.8](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v1.13.8) CPU 运行库。具体平台、大小和校验值见 [offline.rs](../src/speech/offline.rs)。轻词安装包不内置这些文件。

## 应用内在线词典

词典页只下载内置清单中指定版本的 HTTPS 文件。数据在临时目录中按字节数和 SHA-256 验证，SQLite 索引检查通过后才加入用户数据目录下的 `dictionaries`。应用和安装包均不附带这些词典的完整数据。原有 `dict.sqlite` 不会被下载操作替换。

两版 WordNet 和韦氏英英词典（历史版）优先使用 [light-dict-data 2027.01.01](https://github.com/yankoqiu/light-dict-data/releases/tag/2027.01.01) 的 SQLite 压缩包。应用内置[该版本的清单](releases.json)，分别核对 ZIP 和 SQLite 的大小、SHA-256，并检查词头数。只允许 GitHub Releases 下载链接通过 HTTPS 跳转一次到 `release-assets.githubusercontent.com` 或 `objects.githubusercontent.com`。压缩包附带 `LICENSE.txt`，安装后的数据库也保留原许可和转换说明。

如果压缩包无法下载或未通过验证，轻词会丢弃临时文件，自动改用 [catalog.rs](../src/catalog.rs) 中锁定的上游数据重建索引。用户取消时不会重试。牛津、韦氏和剑桥三部英汉双解词典从同一仓库 Release 下载原始 MDX、MDD 或 ZIP，清单为 [bilingual.json](bilingual.json)，只允许上述 Release 跳转。其余四部词典直接使用清单中的上游文件，所有上游直连均禁止重定向。

- ECDICT 英汉词典同时使用下面列出的两份 ipa-dict 文件。
- [Open English Wordnet 2026](https://en-word.net/downloads) 使用项目官网的[标准版 WNDB 压缩包](https://en-word.net/downloads/english-wordnet-2026.zip)，SHA-256 为 `8A53511788BC8C93192BB4ABB27A9A0BC257CEBE09BFECE2A1F6B364D350FB20`。Copyright 2026 by the Open English Wordnet team，使用 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。项目在 Princeton WordNet 基础上持续修订。轻词合并相同词头的英文解释与例句，转换成本机 SQLite 索引，保留原许可声明。
- [WordNet 3.1](https://wordnet.princeton.edu/) 发布包使用[官方原包](https://wordnetcode.princeton.edu/wn3.1.dict.tar.gz)。备用下载使用 [wordnet-db 固定版本](https://github.com/moos/wordnet-db/tree/9e5cbc56523450c50d6655c8ba47bcb9fabf7935/dict) 的四个数据文件。按[数据格式](https://wordnet.princeton.edu/documentation/wndb5wn)提取名词、动词、形容词和副词，合并同一词头的英文释义和例句。WordNet 3.1 Copyright 2011 by Princeton University. All rights reserved. 本机索引的 `license` 表保留数据文件的[许可声明](https://wordnet.princeton.edu/license-and-commercial-use)。
- [Matt Reagan 的 WebstersEnglishDictionary](https://github.com/matthewreagan/WebstersEnglishDictionary/tree/6fb9c92420c3a323e74ffb9d577409f4431cc42a) 提供历史版韦氏英英词典，共 102,217 个词头。原文来自 Project Gutenberg，词义和用法可能陈旧。轻词将 `dictionary_compact.json` 转换为 SQLite 索引，按 [GPL 2.0](webster.txt) 分发。[原始 JSON 与声明](https://github.com/yankoqiu/light-dict-data/releases/download/2027.01.01/webster.source.zip)另行提供，应用只需下载索引。
- [GitHub Vocabulary](https://github.com/tema4p/english-vocabulary/tree/ec22fb574cedddc9d8908c1f55a33da40c288670) 提供英语短语动词、英语习语及核心英语词汇的 ZH 文件。原项目为 [tema4p/english-vocabulary](https://github.com/tema4p/english-vocabulary)，内容使用 [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/)。仅供非商业使用。修改为拆分词头和中文释义、生成本地 SQLite 索引和反查索引。详见[上游署名说明](https://github.com/tema4p/english-vocabulary/blob/ec22fb574cedddc9d8908c1f55a33da40c288670/ATTRIBUTION.md)。

## 来源核对与使用建议

2026-12-31 核对了清单中固定版本的数据。文件校验能确认下载内容与指定版本一致，无法保证释义正确。以下例子来自本地文件抽查，不代表整库错误率。

| 词库 | 核对结果 | 适合用途 |
| --- | --- | --- |
| Open English Wordnet 2026 | 由 Open English Wordnet 社区维护，使用官方标准版数据。收录了 `rizz` 等新词，未包含 Plus 版的专名扩展 | 日常英文释义和例句，优先于旧版 |
| WordNet 3.1 | 将镜像中的 `data.noun`、`data.verb`、`data.adj`、`data.adv` 逐一与[普林斯顿大学原包](https://wordnetcode.princeton.edu/wn3.1.dict.tar.gz)对比，四份文件的 SHA-256 均一致 | 核对英文义项和例句。2011 年版对新词和新义覆盖有限 |
| ECDICT | [上游说明](https://github.com/skywind3000/ECDICT/blob/39cfb9672c0906b63569e0453c2e6abfb9ab182a/README.md)列出了多种来源。基础版 CSV 第 212942 行把 `download` 误写为「卸载, 下栽」，应为「下载」 | 快速查中文和词形，技术词需复核 |
| GitHub Vocabulary 三份词表 | 短语动词、习语、核心词汇来自同一个项目。核心词汇文件虽有 Oxford 字样，未见牛津出版社对中文释义的授权或编审说明。5,312 行中按英文词头去首尾空白并忽略大小写后有 4,949 个不同词头。部分重复源自多义，另有 9 行完全重复 | 背词和搭配补充。部分习语用斜杠合写多个变体，按单一变体查找可能漏掉 |
| 历史版韦氏 | [转录项目](https://github.com/matthewreagan/WebstersEnglishDictionary)提示存在错漏。例如 `computer` 只收录了做计算的人这一旧义 | 阅读较早的英文文本，不宜用来判断当代用法 |

新建 ECDICT 索引时，轻词会在词头与原文匹配时修正 `download`、`upload` 和 `laptop` 的中文释义，中文反查索引也采用修正后的文本。原始文件及已有 SQLite 词库保持不变，旧版词库需重新导入才会应用勘误。

## 服务图标

翻译服务图标来自 [Lobe Icons](https://github.com/lobehub/lobe-icons) 的 `@lobehub/icons-static-svg@1.107.0`，Copyright (c) 2023 LobeHub，[MIT 许可](../assets/providers/LICENSE.txt)。统一 SVG 画布尺寸，并为单色图标指定前景色。品牌标识仅用于辨认服务商。

## 可选本机数据

在 Windows 下完成 `cargo build --locked --release` 后，关闭轻词，按需运行 `.\data\prepare.ps1`。脚本只下载固定版本的公开数据和说明到 `target/ecdict`，校验三份数据文件后在 `target/release` 创建或替换 `dict.sqlite`。启动应用不会下载词库。清理 Cargo 产物前请备份自己导入的数据。

| 数据 | 来源与版本 | SHA-256 |
| --- | --- | --- |
| ecdict.csv | [ECDICT 基础版](https://github.com/skywind3000/ECDICT/tree/39cfb9672c0906b63569e0453c2e6abfb9ab182a) | `D1ECBDF9EE2B920AFB6F430CA6B6BB9F559588CF0DFF86E04BD255F9390843CC` |
| en_UK.txt | [ipa-dict 英式](https://github.com/open-dict-data/ipa-dict/blob/972cd67dd5f96bc5660e28070cde26e3928abcd7/data/en_UK.txt) | `221394CAEF0CF723B4F2DF81A98AC33191293257B88AED5B1FB89466D3A0DC77` |
| en_US.txt | [ipa-dict 美式](https://github.com/open-dict-data/ipa-dict/blob/972cd67dd5f96bc5660e28070cde26e3928abcd7/data/en_US.txt) | `2AF6F154A5C363275F052D1F85ACEDEF38ED185CA9745AA4314BE77F6B70DE67` |

ECDICT 仓库附 [MIT 许可](https://github.com/skywind3000/ECDICT/blob/39cfb9672c0906b63569e0453c2e6abfb9ab182a/LICENSE)，Copyright (c) 2025 Linwei。导入非空的中译、原词、词性和主要词形，保留多个候选。中文索引使用连续汉字，按整段精确匹配，最长 12 字。忽略口音不确定的 phonetic。

中文反查使用内置的[英文词频顺序表](frequency.txt)，取自同一版本的 ECDICT，文件内含上游 MIT 许可。提取 bnc 或 frq 名次在 1 至 5000 的纯英文字母词头，合并大小写，按两列中更靠前的有效名次排序，共 5,564 个词。表中不含释义，不会单独产生查询结果。已有本地词典可直接使用。在项目根目录准备好上述 target/ecdict 数据与许可文件后，运行 `cargo run --locked --no-default-features --example frequency` 即可重新生成。

[ipa-dict 的来源说明](https://github.com/open-dict-data/ipa-dict/tree/972cd67dd5f96bc5660e28070cde26e3928abcd7#credits)区分各数据集的上游许可。仓库一般许可为 MIT，Copyright (c) 2016 dohliam。美式来自 lingz 的 cmudict-ipa 及 kylebgorman 的 syllabify，英式来自 leoboiko 的 [ipacards](https://github.com/leoboiko/ipacards)（GPL 3.0）。每行以制表符分隔词头和 IPA，按词头规范化结果关联，未命中的口音留空。

下载数据及转换结果只供本机验证。打包脚本不分发这些文件。若另行分发，需逐项核查上游权利与许可、保留适用的署名及许可文本并处理对应的源数据和修改说明。当前未完成再分发审核。

## 自行导入

### 个人词典来源

「常用词典」提供牛津、韦氏和剑桥三个英汉词典下载入口。[下载清单](bilingual.json)记录 light-dict-data 发布文件链接、大小和校验值；原始文件来自 FreeMdict 的第三方分享，版权归各出版方所有。词典文件不随应用分发，仅在点击「下载」后获取。本项目未获得出版方授权，请确认自己有权使用后再下载。

如需使用自己的来源或本地副本，将 `personal-sources.json` 放在当前用户的轻词数据目录（Windows 为 `%LOCALAPPDATA%\LightDict`），重启轻词。清单只覆盖其中指定的词典，其他词典仍使用默认链接。

清单的 `books` 对象按 `oxford`、`merriam-webster`、`cambridge` 标识词典。每部填写 `edition`（显示的版本说明）、`format`（`mdx` 或 `zip`）和 `file`。后者包含 HTTPS 地址 `url`、字节数 `bytes` 和十六进制 `sha256`。独立 MDX 可另填相同结构的 `images` 指向配套 MDD。ZIP 中只读取一部 MDX 和可选的同名 MDD。单个文件上限 1 GiB。只有 `https://github.com/yankoqiu/light-dict-data/releases/download/` 下的地址可通过 HTTPS 跳转一次到 `release-assets.githubusercontent.com` 或 `objects.githubusercontent.com`，其余下载不跟随重定向。

可以将 `cache` 设为本地目录的绝对路径。原文件以词典标识命名，如 `oxford.zip` 或 `cambridge.mdx`。轻词只在用户点击下载后读取文件，缺失时从对应的 HTTPS 地址获取。两种方式都核对字节数和 SHA-256。校验只能确认内容与清单一致，请自行确认来源和授权。个人清单和文件都不要提交到公开仓库。

### 分别导入自备的牛津、韦氏、剑桥和其他词库

在「我的词典 → 自备词典」中通过「其他自备词典」导入。[imports.json](imports.json) 保留旧索引和命令行导入所需的名称与标识。牛津高阶英汉双解、韦氏高阶英汉双解和剑桥英汉词典的原始文件由 light-dict-data 发布，版权归各出版方所有，本项目未获得公开分发授权。相关说明见[牛津词典数据](https://languages.oup.com/products/dictionary-language-datasets/)、[韦氏 API 条款](https://dictionaryapi.com/info/terms-of-service)和[剑桥数据许可](https://dictionary.cambridge.org/license)。

- **MDX** 使用 [mdictlib](https://docs.rs/mdictlib/) 读取可直接打开的文字词条，提取纯文本并解析 `@@@LINK=` 跳转。不会执行网页脚本或访问外部资源。需要口令或专有阅读器的词典请使用原出版方提供的软件。
- **MDD** 可选。放在 MDX 旁边，文件名相同，仅扩展名不同。每个词条从首张引用的本地 PNG/JPEG 插图生成缩略图，跳过超过 4 MiB 的图片。暂不支持分卷、音频和原版排版。
- **CSV** 使用 UTF-8，首行需有 `word,translation` 两列，分别存放英文词头和中文或英文释义，可选 `pos,exchange` 列。释义中有英文逗号时用双引号包裹。

也可退出轻词后，在项目目录选择以下命令。请只导入有权使用的文件。

```sh
cargo run --locked --no-default-features --bin import -- --source cambridge cambridge.csv
cargo run --locked --no-default-features --bin import -- --source oxford oxford.mdx
cargo run --locked --no-default-features --bin import -- --source merriam-webster merriam-webster.mdx
cargo run --locked --no-default-features --bin import -- --source user-dictionary light-dict.mdx
```

来源名称由导入者指定，工具不核验出版社身份。牛津、韦氏和剑桥的预设入口各有一个独立索引。「其他自备词典」和命令行的 `--source user-dictionary` 支持多部个人词典，名称取自文件名，不含扩展名。同名导入不会覆盖已有数据。通过命令行导入后重启轻词，可以在「我的词典」中浏览、停用或移除。移除索引不影响原文件。

### 导入或替换基础词典

```sh
cargo run --release --locked --bin import -- ecdict.csv
cargo run --release --locked --bin import -- ecdict.csv target/release/dict.sqlite en_UK.txt en_US.txt
```

不传输出路径时写入当前用户 LightDict 数据目录。应用优先使用该目录，其次查找可执行文件旁的同名数据库。两处都不存在时使用内置样本。导入时先建临时数据库，成功后替换目标文件，重启应用生效。

## Windows 本地框选识别

内置 [PaddleOCR PP-OCRv5_mobile_rec](https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx/tree/ed152b8b495f84de93cda5709d768548a9127622)，按 [Apache License 2.0](../assets/ocr/LICENSE.txt) 再分发。[署名与变动说明](../assets/ocr/NOTICE.txt)和许可证随 Windows 程序资源及安装包一起分发。该模型仅在框选识别时由本机 Windows ML 加载。

| 原始文件 | SHA-256 | 项目内文件 |
| --- | --- | --- |
| inference.onnx | `da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092` | assets/ocr/PP-OCRv5_mobile_rec.onnx，内容未修改 |
| inference.yml | `5dfeb2777f6d0db8177d8128a8acfcf6e6276dc4ac73ea3bf0dc06d6a5e85d8e` | assets/ocr/keys.txt，按原顺序导出 PostProcess.character_dict 的 18,383 个字符标签，每行一个，保留全角空格 |
