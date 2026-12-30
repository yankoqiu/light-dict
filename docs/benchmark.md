# LightDict Windows 初测

2026-12-30，Windows 11 家庭中文版 10.0.26200 x64，AMD Ryzen 7 6800H，16 个逻辑处理器，约 15.2 GiB 可见内存。系统报告 AMD Radeon Graphics 和 GameViewer 虚拟显示适配器。GPUI 示例渲染比例为 175%。Rust 1.101.0 MSVC，GPUI 和 gpui_platform 0.3.0，Release 构建。此记录不代表其他硬件或打包环境。

| 项目 | 结果 | 范围 |
| --- | --- | --- |
| 仅托盘私有工作集峰值 | 4.836 MiB | 300 个样本，最大 5,070,848 字节。无窗口，未注册热键与鼠标钩子 |
| 仅托盘平均 CPU | 0.014% | 进程 CPU 时间增量除以采样时长和 16 个逻辑处理器 |
| 内置示例热查询 P95 | 0.0256 ms | 内存 SQLite，早期构建 |
| ECDICT 热查询 P95 | 0.1814 ms，复测 0.1361 ms | 只读 SQLite，161,222,656 字节，770,238 条中译记录，其中英式 IPA 64,321 条、美式 IPA 83,421 条 |

**复现方式**　在 Windows PowerShell 中先构建 Release。准备[可选词库](../data/SOURCES.md)后执行以下命令。

```powershell
$env:LIGHTDICT_BENCH_DB = "target/release/dict.sqlite"
cargo test --locked --release --test bench -- --ignored --nocapture
.\packaging\windows\bench-idle.ps1
.\packaging\windows\test-ocr.ps1 -FirstWord green
```

查词交替使用 went、颜色、give up、colour、run，预热 5 次，测量 100 次，升序取第 95 次。计时范围仅含 lookup，不含进程启动、下载、建库、输入、显示和语音。托盘脚本使用独立的 `--bench-idle` 进程，启动后等 60 秒，再按秒用系统性能计数器采样 5 分钟，保存到 target/bench/idle.csv。计数不包括共享内存或 GPU 显存。这组结果只适用于仅托盘原型，尚不能证明完整应用满足待机上限。

## OCR 与语音

仅枚举到 zh-Hans-CN 系统识别器。裸 exe 的 OCR 子进程通过匿名管道接收 540 × 112 BGRA 自制图，浅色与深色的 green world 均正确返回两个词框。浅底 hello world 的 hello 被识别为 he110，当前点击命中逻辑拒绝将此混合串截断成 he。需要安装英文识别组件后复测原样本。窗口测试枚举到美式语音，没有可用英式语音，未试听。

## 尚待测量

- 算入热键与取词钩子的完整待机、词卡显示、打开关闭 100 轮后的回落，记录 GPU、驱动版本与 OCR 进程峰值。
- 预热后各执行 100 次 Alt+Q 到可输入、强制 OCR 点词到卡片可见，分别计算 P95。冷启动、跨屏、识别准确率和网络首字延迟单列。
- macOS、签名安装环境以及真实服务均无测量数据。
