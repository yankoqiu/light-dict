<p align="center">
  <img src="assets/wing.png" width="48" alt="">
</p>
<h1 align="center">轻词 LightDict</h1>
<p align="center">Windows 和 macOS 上的离线英汉词典，支持点词、框选识别和整句翻译。</p>
<p align="center">
  <a href="https://github.com/yankoqiu/light-dict/releases">查看发布版本</a> ·
  <a href="#常用快捷键">常用快捷键</a> ·
  <a href="docs/usage.md">使用指南</a> ·
  <a href="https://github.com/yankoqiu/light-dict/issues">反馈问题</a>
</p>

按住 **Alt**（Mac 上用 **Option**）单击英文单词，词卡就会出现在鼠标旁边。比如点一下 **went**，就能看到原形 **go**、英美音标和常用搭配。点小喇叭听发音，点 **go out** 继续查短语。

<p align="center">
  <img src="docs/images/word.webp" width="520" alt="查询 went，词卡显示它是 go 的过去式，并列出英美发音和短语 go out">
</p>

## 第一次使用

1. **安装轻词。** 在[版本页](https://github.com/yankoqiu/light-dict/releases)查看公开的安装包。Windows 10/11 x64 选 `.exe`，搭载 Apple 芯片且运行 macOS 14 或更高版本的 Mac 选 `.dmg`。如果列表为空，说明还没有公开版本。
2. **下载词典。** 点击窗口左上角的羽翼，打开「我的词典」。轻词内置一部小型示例词典。日常查中文释义推荐下载 **ECDICT 英汉词典**，想看英文释义和例句再加 **Open English Wordnet 2026**。
3. **试着查一个词。** 在 Windows 上按 `Alt + Q`，在 Mac 上按 `⌃ ⇧ Q`，输入 `give up` 或「颜色」，按回车。词典下载后可以离线使用，无需配置翻译服务。

<p align="center">
  <img src="docs/images/library.webp" width="620" alt="我的词典页面，可下载 ECDICT 和两版 WordNet，也可浏览或停用已安装的词典">
</p>

**已有自己的词典？** 在「我的词典 → 自备词典」找到「其他自备词典」，点「导入」选择 MDX 或 UTF-8 CSV 文件。可以导入多部词典，名称取自文件名，每部都能单独启用或移除。同名 MDD 可提供插图。[下载示例试一试](https://github.com/yankoqiu/light-dict-data/tree/main/samples)。

## 图片里的字也能查

按 Windows 的 `Alt + A` 或 Mac 的 `⌃ ⇧ A`，拖框选中图片或扫描版 PDF 里的文字。识别后可以直接改字、合并换行。开启整句翻译后，译文就显示在原文下方。

<p align="center">
  <img src="docs/images/reading.webp" width="520" alt="深色模式下，框选识别的英文原文和中文译文显示在同一张卡片中">
</p>

读到生词时，按住 Alt 或 Option 单击原文或译文中的英文单词。按一次 `Esc` 回到原句，再按一次关闭窗口。

## 翻译和 AI 讲解

打开「设置 → 翻译服务」，可以分别选择整句翻译和 AI 讲解。比如用 **DeepL** 翻译整句，再用 **ChatGPT、Claude 或 Gemini** 讲解难懂的短语。也可以连接本机运行的 **Ollama** 或 **LM Studio**。

<p align="center">
  <img src="docs/images/services.webp" width="620" alt="翻译服务设置，包含 Google 翻译、DeepL、DeepSeek、ChatGPT、Claude、Gemini 和本地模型等选项">
</p>

选好服务，按提示填写 API 密钥等凭据。使用 AI 时可点「获取模型」，选好后点「测试连接」，确认成功再保存。在线服务可能收费，测试也会发出一次请求。

## 听单词和整句发音

在「设置 → 语音服务」选择系统语音、Kokoro 离线语音或自己的语音 API。可以先试听，再点「保存并使用」。想离线听英式、美式和普通话，可单独下载 [Kokoro 语音包](https://github.com/yankoqiu/light-dict-data/releases/tag/voices-v1.0)，含运行组件合计约 136 MB。翻译窗口里的「原文」和「译文」可分别朗读，再点一次停止。

**隐私**　查词、文字识别、系统语音和 Kokoro 朗读都在本机完成，截图不会上传。在线翻译会把待译文字发给所选服务。语音 API 只在点击朗读或试听时发送对应文字或固定例句。AI 讲解由你主动触发。

## 常用快捷键

| 操作 | Windows | macOS |
| --- | --- | --- |
| 点词 | Alt + 单击 | ⌥ + 单击 |
| 打开查词窗口 | Alt + Q | ⌃ ⇧ Q |
| 查询选中文字 | Alt + Shift + Q | ⌃ ⇧ S |
| 框选识别 | Alt + A | ⌃ ⇧ A |
| 查询剪贴板 | Alt + C | ⌃ ⇧ C |

Mac 上的 ⌃、⇧、⌥ 分别是 Control、Shift、Option。首次点词或框选时，请按提示授予对应权限。快捷键、外观和发音偏好都可以在「常规设置」里调整。

## 了解更多

轻词使用 Rust 和 GPUI 构建，SQLite 存储本地词典。Windows 使用系统 OCR 和 PP-OCRv5，macOS 使用 Apple Vision。

[使用指南](docs/usage.md) · [词库来源与导入](data/SOURCES.md) · [离线词典仓库](https://github.com/yankoqiu/light-dict-data) · [开发文档](docs/DEVELOPMENT.md)
