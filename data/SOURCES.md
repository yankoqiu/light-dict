# 词库及发音资源

仓库自带的 `sample.csv` 和 `tests/fixtures` 为本项目编写的小样本，随程序内置。示例不保证覆盖所有地区的读音。英美拼写对照为手工整理，系统语音来自本机，按地区匹配，缺失时不替换。

## 应用内在线词典

词典页使用内置清单，只连接固定版本的 HTTPS 数据文件，不接受重定向。数据在临时目录中按字节数和 SHA-256 验证，成功生成 SQLite 索引后才加入用户数据目录下的 `dictionaries`。版本、校验值和文件名见 [catalog.rs](../src/catalog.rs)。应用和安装包均不附带这些词典的完整数据。原有 `dict.sqlite` 不会被下载操作替换。

- ECDICT 英汉词典同时使用下面列出的两份 ipa-dict 文件。
- [Matt Reagan 的 WebstersEnglishDictionary](https://github.com/matthewreagan/WebstersEnglishDictionary/tree/6fb9c92420c3a323e74ffb9d577409f4431cc42a) 提供韦氏英英词典的历史版本。选用 `dictionary_compact.json`，将词头与释义转换为本地索引。上游标注样例输出为 GPL 2.0，原文来自 Project Gutenberg。词义和用法可能陈旧。
- [GitHub Vocabulary](https://github.com/tema4p/english-vocabulary/tree/ec22fb574cedddc9d8908c1f55a33da40c288670) 提供英语短语动词、英语习语及核心英语词汇的 ZH 文件。原项目为 [tema4p/english-vocabulary](https://github.com/tema4p/english-vocabulary)，内容使用 [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/)。仅供非商业使用。修改为拆分词头和中文释义、生成本地 SQLite 索引和反查索引。详见[上游署名说明](https://github.com/tema4p/english-vocabulary/blob/ec22fb574cedddc9d8908c1f55a33da40c288670/ATTRIBUTION.md)。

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
