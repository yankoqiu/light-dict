# LightDict 0.2.0 开发版验收

2026-12-30 在 Windows 11 x64 上执行。Windows 10、Apple 芯片 Mac 和 Intel Mac 未实测。CI 配置在 `.github/workflows/desktop.yml`，本次没有触发远端 CI。

| 原计划 | 当前实现与 Windows 证据 | 发布前仍需验证 |
| --- | --- | --- |
| 1 桌面 | GPUI 搜索、词卡、词典列表、词条浏览、设置、服务表单、错误提示与录制状态已预览。模拟按键验证有效组合、无效输入、重复冲突、Esc 取消及保留原查询。浮层出现前后下方控件像素一致 | 实测系统热键改绑、冲突和取消恢复。在编辑器、网页上验证不抢焦点、不触发链接、中文输入法、长按、托盘恢复和退出。检查多屏及不同 DPI |
| 2 词典 | 五部在线词典真实下载、校验、导入、检索和重开通过。已验证本地词典保留、单独停用、移除、分页、损坏文件拒绝及下载前取消。实机枚举到美式语音，英式语音缺失时已显示不可用 | 安装另一套语音后试听，复核 IPA 及同形异音词 |
| 3 点词 | UI Automation、Windows OCR 子进程、匿名管道、边界和缩放测试。裸 exe 在本机可调用 OCR，英文存在误认 | 签名 MSIX 中分别验证英语、中文、缺语言包场景。网页、PDF、静态图片各测 30 次 |
| 4–6 输入、选区、剪贴板、框选 | Windows 隐藏 Edit 控件选中和空选区测试通过。分派、一次读取、空内容、取消编号、选区裁剪和图像长度检查通过。另用隐藏分层窗口检查反向框选与误点重画。仅安装简体中文 OCR 的 Windows 机器上，20 组自制样例的逐行完全匹配由 8 组提高到 19 组，5 组不同字体或字号的英文逗号短句均匹配。仍有大写 I 和小写 l 混淆。这组样例不代表实际网页或文档的准确率 | 浏览器、PDF 与编辑器选区兼容性、系统剪贴板竞争、跨屏拖动、Esc 中断和迟到结果实测 |
| 7 设置与预算 | 口音切换、旧配置兼容、动效开关持久化、假凭据、地址变更、并发额度、月末切换与本机回环测试通过 | 系统凭据库增删改、拒绝授权、跨月与切换服务的交互 |
| 8–9 翻译 | Azure、百度、Google Basic v2、DeepL 和 Chat 请求构造及响应样本测试。回环测试验证单次请求、拒绝重定向、流式对账和取消。模型发现使用本地模拟服务，交互测试使用固定模型列表 | 所有真实服务均未验证。DeepSeek、Magpie、Ollama、LM Studio 和自定义模型没有调用，未使用个人凭据 |
| 10 学习 | 需手动输入并确认上下文，另有独立学习解析。离线验证字段和数据范围 | 双向各 20 条人工翻译质量评估，模型异常联调 |
| 11 性能 | 见[测量记录](benchmark.md) | 完整待机、热键和 OCR 端到端延迟、GPU 占用、100 轮回收 |
| 12 打包 | Windows SDK MakeAppx 可生成未签名开发包 | 签名、干净系统安装升级卸载、权限变化、重启和退出 |

## 发布

1. 修改 `Cargo.toml` 的 `version`，运行 `cargo check` 同步 `Cargo.lock`，然后提交。
2. 打相同版本的 tag 并推送，例如 `git tag v0.3.0`，再运行 `git push origin v0.3.0`。
3. GitHub Actions 按 `.github/workflows/release.yml` 核对 tag 与版本号，运行测试并打包。两端都成功后，`LightDict-0.3.0-windows-x64-setup.exe` 和 `LightDict-0.3.0-macos-arm64.dmg` 会出现在 GitHub Releases 的草稿里。
4. 下载草稿中的安装包，按下面两节验证，再点发布。
5. 正式发布后，用支持更新的旧版打开「软件更新」，核对版本、更新说明和本机安装包。草稿和预发布版不会触发提示。保留上面的标签及文件命名格式，并确认两个附件在 GitHub Releases 接口中都有 `sha256:` 开头的 `digest`，否则轻词只能引导用户前往发布页。

安装包没有代码签名。Windows 会显示 SmartScreen 提示。macOS 首次打开时，需在「系统设置 → 隐私与安全性」中放行，每次升级后还要重新授予辅助功能和屏幕录制权限。

## Windows

1. 在仓库根目录按[开发文档](DEVELOPMENT.md)构建。直接运行 `target/release/light-dict.exe`，可独立搭配相同目录的 `dict.sqlite` 使用。仅需测试窗口时加 `--smoke-test`，不安装输入钩子，不触发外部请求。
2. `.\packaging\windows\test-ocr.ps1 -FirstWord green` 检查两份点词样本。默认单词 hello 是已知困难样本。另运行 `.\packaging\windows\test-ocr.ps1 -Regions` 在内存中绘制 20 组[框选样本](../tests/fixtures/ocr-regions.json)，按大小写、空格和标点完全匹配计数。两项测试都不会采集屏幕。真实识别需在系统语言选项中安装相应 OCR 能力，语音需分别安装英语（美国）和英语（英国）。
3. 在安装了 Windows SDK 的 PowerShell 中运行 `.\packaging\windows\package.ps1`。输出 `target/LightDict-unsigned.msix`，只含程序与示例词库。发布时将 Publisher 设置为签名证书主体，使用受信任的代码签名证书签名并验证。不要把证书私钥放进项目。当前未签名文件仅供打包验证。

## macOS

- 在 Apple 芯片 Mac 和 Xcode 环境下运行 `MACOSX_DEPLOYMENT_TARGET=14.0 cargo test --locked --all-targets` 和 `sh packaging/macos/package.sh`。AppKit 入口、Option 单击拦截、AX、ScreenCaptureKit、Vision、AVSpeechSynthesizer 和钥匙串均待实机验证。Vision 目前在应用后台线程执行，未实现计划的 XPC 隔离。
- 分别测试未授权、授权、撤销及重新授权。检查 ⌃⇧S 能否读取普通选区及拒绝安全输入框。没有可用的事件拦截时点词手势不可用，验证手动输入、菜单栏和剪贴板快捷键。检查不同缩放和负原点下的点词、框选和多屏阅读顺序。
- 打包脚本在 `target` 生成 dmg。指定 SIGN_IDENTITY 时使用该证书签名，否则只做临时签名。正式分发还需 Developer ID、公证、装订票据及全新系统验证。未执行 Developer ID 签名或公证。
