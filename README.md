<p align="center">
  <img src="assets/wing.png" width="48" alt="">
</p>
<h1 align="center">轻词 LightDict</h1>
<p align="center">Windows 和 macOS 上的离线英汉词典。框选翻译，直接在句中点词，读不懂的地方再让 AI 讲一讲。</p>
<p align="center">
  <a href="https://github.com/yankoqiu/light-dict/releases/latest"><strong>下载轻词</strong></a> ·
  <a href="#翻译后在句子里点词">句中点词</a> ·
  <a href="#第一次使用">第一次使用</a> ·
  <a href="#常用快捷键">常用快捷键</a> ·
  <a href="docs/usage.md">使用指南</a> ·
  <a href="https://github.com/yankoqiu/light-dict/issues">反馈问题</a>
</p>

## 点一下，看看这个词怎么用

按住 **Alt**（Mac 上用 **Option**）单击英文单词，词卡就会出现在鼠标旁边。比如查 `name`，一眼就能看到它作名词和动词时的不同含义。点音标听发音，点底部的左右箭头切换词典。

<p align="center">
  <img src="docs/images/word.webp" width="540" alt="name 的简明词卡，按名词和动词列出中文释义，附英美音标和双语例句">
</p>

在牛津、韦氏、剑桥等双解词典里，点[详细释义](docs/images/meanings.webp)可以逐条对照英文解释和双语例句，切到「词典全文」还能看更多用法。查 [went](docs/images/forms.webp) 时，轻词会标出它是 `go` 的过去式，点 `go out` 就能接着查短语。

## 翻译后在句子里点词

翻译完 **How do you handle stress?**，想知道 `handle` 在这里为什么译成「应对」？**按住 Alt 单击原句里的 `handle`**（Mac 上用 **Option**），就能在译文下方展开词卡。

<p align="center">
  <img src="docs/images/inline-word.webp" width="540" alt="翻译 How do you handle stress? 后单击 handle，原词高亮，译文下方展开音标、动词和名词释义及双语例句">
</p>

原句里的 `handle` 会高亮。对照译文和词卡，就能看出它在这里用作动词，意思是「处理、应付」。你可以听发音、切换词典，也可以按住 Alt 或 Option 继续点下一个词。按一次 `Esc` 就能收起词卡，回到刚才的阅读位置。

**图片和扫描版 PDF 也可以。** 按 Windows 的 `Alt + A` 或 Mac 的 `⌃ ⇧ A` 框选文字，识别后可以改字、合并换行。开启整句翻译后，原文和译文里的英文单词都能用同样的方式查。

## 再看 AI 怎么讲这句话

句中点词用的是本地词典。想知道 `handle stress` 还能怎么说，或者为什么问句里要加 `do`？启用 AI 讲解后，点底部的「学习解析」就能看到短语、语法和双语例句。

<p align="center">
  <img src="docs/images/reading.webp" width="540" alt="同一句话的学习解析，展示 handle stress 和 deal with stress 的用法、How do you 问句结构和双语例句">
</p>

## 我怎么搭配百度翻译和 Magpie

我平时用 **百度翻译** 翻整句，因为在我这边出结果比较快。做 AI 解析时，我用 **[Magpie](https://github.com/yetone/magpie)** 接入国内模型，薅点免费算力。遇到想弄懂的表达，我才点「学习解析」，让 AI 结合原句讲讲用法。

在「设置 → 翻译服务」里，两个用途可以分开选。

- **百度翻译**　填好 APP ID 和密钥，勾选「用于整句翻译」，保存。
- **Magpie**　先在 Magpie 里接好模型，再回到轻词选 Magpie，点「获取模型」或手动填入模型名，只勾选「用于 AI 讲解」，保存。

<p align="center">
  <img src="docs/images/services.webp" width="600" alt="翻译服务配置示例，已保存的百度翻译用于整句翻译，Magpie 用于 AI 讲解">
</p>

也可以接入 DeepL、ChatGPT、Claude、Gemini、通义千问，或用 Ollama、LM Studio 运行本地模型。免费额度和费用取决于所用的模型服务，点「测试连接」也会发送一次请求。[查看配置步骤](docs/usage.md#翻译和讲解)

## 第一次使用

1. [下载安装包](https://github.com/yankoqiu/light-dict/releases/latest)。Windows 10/11 x64 选 `.exe`，搭载 Apple 芯片且运行 macOS 14 或更高版本的 Mac 选 `.dmg`。
2. 点窗口左上角的羽翼，打开「我的词典」。轻词内置一部小型示例词典。日常看中文释义可以先下载 **ECDICT**，想对照英文解释和例句可以选英汉双解词典。
3. 按 Windows 的 `Alt + Q` 或 Mac 的 `⌃ ⇧ Q`，输入 `give up` 或「颜色」试试。**词典下载后可以离线查词，无需配置翻译服务。**

<p align="center">
  <img src="docs/images/library.webp" width="600" alt="我的词典页面，在常用词典中下载牛津、韦氏、剑桥、ECDICT 或 WordNet">
</p>

**已有自己的词典？** 在「自备词典」里点「导入」，选择 MDX 或 UTF-8 CSV。每部词典都能单独启用或移除，同名 MDD 可以提供插图。使用第三方词典前，请确认自己有权使用。[试用示例词典](https://github.com/yankoqiu/light-dict-data/tree/main/samples) · [查看词库来源](data/SOURCES.md)

**怎么更新？** 打开「设置 → 软件更新」，或在托盘、菜单栏中点「检查更新」。也可以开启每天一次的检查，发现新版时设置图标会显示小圆点。[更新步骤](docs/usage.md#如何更新轻词)

## 听单词和整句发音

默认用电脑的系统语音。想换声音，在[语音服务](docs/images/voice.webp)里试听美式、英式和普通话，再点「保存并使用」。也可以下载 [Kokoro 离线语音包](https://github.com/yankoqiu/light-dict-data/releases/tag/voices-v1.0)（含运行组件约 136 MB），或接入自己的语音 API。翻译窗口里的「原文」和「译文」可以分别朗读。

## 常用快捷键

| 操作 | Windows | macOS |
| --- | --- | --- |
| 点词 | Alt + 单击 | ⌥ + 单击 |
| 收起句中词卡，返回原句 | Esc | Esc |
| 打开查词窗口 | Alt + Q | ⌃ ⇧ Q |
| 查询选中文字 | Alt + Shift + Q | ⌃ ⇧ S |
| 框选识别 | Alt + A | ⌃ ⇧ A |
| 查询剪贴板 | Alt + C | ⌃ ⇧ C |

Mac 上的 ⌃、⇧、⌥ 分别是 Control、Shift、Option。首次点词或框选时，请按提示授予对应权限。快捷键、外观和英语口音可以在「常规设置」里调整。

## 隐私与技术

查词、文字识别、系统语音和 Kokoro 朗读都在本机完成，截图不会上传。在线翻译会发送待译文本，手动触发 AI 讲解时会发送相关文字和上下文。语音 API 在朗读或试听时发送对应文本。Magpie 等本机网关也可能把请求转发给上游服务。

轻词用 Rust 和 GPUI 构建，用 SQLite 存储本地词典。Windows 使用系统 OCR 和 PP-OCRv5，macOS 使用 Apple Vision。

[使用指南](docs/usage.md) · [离线词典仓库](https://github.com/yankoqiu/light-dict-data) · [开发文档](docs/DEVELOPMENT.md)
