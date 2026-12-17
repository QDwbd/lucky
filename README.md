# Lucky

Windows 上的 mihomo 客户端，Tauri + React + Rust。只支持 Windows，不支持 macOS / Linux。

## 安装

从 Release 下载安装包，exe（NSIS）或 MSI 都行，功能一样。

只在线安装：系统缺 WebView2 时安装器会联网装上，不带离线包，安装包不到 50M。

卸载会删干净全部数据、缓存、注册表项和系统服务，电脑里不留任何东西；升级安装不清数据，配置保留。

## 功能

- 配置管理：订阅链接导入、本地 YAML 文件导入、深链 `lucky://` 导入
  - 本地文件用系统原生选文件窗口
  - 深链导入前先弹确认框显示完整链接，确认了才导入
  - 顶部导入可开关「通过系统代理导入」
- 代理模式：系统代理、TUN 模式
  - TUN 服务模式需管理员权限安装系统服务
  - 卸载时服务一并停掉删除
- 内核更新：正式版与 alpha 都从 mihomo 官方（MetaCubeX/mihomo）获取，带版本校验和失败回滚
- 无应用自动更新：新版本手动下载安装包升级，升级不清数据
- 托盘菜单、全局快捷键、开机自启
- 界面语言：简体中文 / English / Русский

## 构建

需要：

- [Git](https://git-scm.com/)
- [Node.js](https://nodejs.org/) LTS
- [pnpm](https://pnpm.io/installation) 9
- [Rust](https://www.rust-lang.org/tools/install)（`rust-toolchain` 已钉 1.100.1，自动选用）
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/)（MSVC）
- [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)（Win11 自带，Win10 装了 Edge 也有）

```bash
git clone https://github.com/QDwbd/lucky.git
cd lucky
pnpm install
pnpm check   # 下载 mihomo 内核、服务程序、wintun、geo 数据等运行时资源
pnpm dev     # 开发
pnpm build   # 打包 exe / MSI 安装包
```

`pnpm check` 下载的资源都带 sha256 校验，校验不过构建直接失败。强制重新下载加 `--force`。

| 命令 | 说明 |
| --- | --- |
| `pnpm dev` | 启动 Tauri 开发环境 |
| `pnpm web:dev` | 只启动前端预览（端口 3000） |
| `pnpm web:build` | 构建前端静态资源 |
| `pnpm check` | 下载 sidecar 与运行时资源 |
| `pnpm build` | 构建 Windows x64 安装包（NSIS / MSI） |
| `pnpm lint` | 全部代码检查 |
| `pnpm test:backend` | Rust 后端测试 |
| `pnpm fmt` | 格式化代码 |

构建产物在 `backend/target/x86_64-pc-windows-msvc/release/bundle/`。

CI 只有 mihomo 正式版更新时才构建并发布 Release，普通 push 只更新版本清单，不构建。

依赖版本由 `pnpm-lock.yaml` 与 `backend/Cargo.lock` 钉死，每次构建用的版本一致。

## 数据

配置、订阅缓存、日志在用户目录下（`%USERPROFILE%\.config\lucky` 等）。也可在设置里改数据目录，或用便携模式（程序目录建 `.config/PORTABLE` 标记文件）。

当前配置损坏时启动会弹错误框报错，不会以空配置启动覆盖原配置。

## 常见问题

**构建提示找不到 sidecar**：先跑 `pnpm check` 下载内核与资源。下载慢可设 `HTTP_PROXY` / `HTTPS_PROXY`。

**打开没反应**：多半是系统没 WebView2，装 Edge 或 WebView2 Runtime 后再开。

**卸载后数据还在吗**：不在，全部删干净。想保留配置先自己备份。

## 许可证

GPL-3.0
