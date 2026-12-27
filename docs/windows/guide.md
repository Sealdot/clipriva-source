# ClipRiva Windows 纯文本预览版 1

Windows 11 x64 · 应用版本 2.0.0-alpha.1 · 简体中文 · 未签名的便携预览版

## 安装与更新

1. 从项目的 Windows 预发布页获取 ZIP 与同名 .zip.sha256。用 PowerShell 的
   `Get-FileHash -Algorithm SHA256 -LiteralPath <ZIP路径>` 核对摘要。来源或校验有疑问时请停止。
2. 将整个 ZIP 解压到可写文件夹，运行 ClipRiva.exe。需要 Microsoft Edge WebView2 Runtime
   和 Windows 11 系统库。缺少运行时时请先通过微软或组织批准的渠道安装。
   无需 Node、Rust、.NET Desktop Runtime 或单独的 SQLite 安装。程序不会自行下载组件。
3. 更新前从托盘退出，备份下述整个数据目录，再将新版解压到新文件夹。不要混用新旧程序文件。
   保留旧目录可用于回退，若数据库版本已变化，请同时还原对应备份。
   本预览版没有自动更新或跨平台数据库迁移。卸载前先退出，删除程序文件夹不会删除历史。

## 使用

- 首次启动先决定是否启用。可先在偏好设置里填写排除的进程名，再到剪贴历史点“启用采集”。
  只有此后新复制的普通文本才会进入历史。关闭窗口会保留托盘，暂停和退出可从托盘操作。
  再次启动时，如果已有实例占用本机数据目录，新进程会安静退出。请通过托盘打开原窗口。
- 复制两段普通文本，在剪贴历史搜索第一段，或用 Ctrl + Shift + 空格打开快速搜索。
  输入关键词，用 ↑ ↓ 选择，按 Enter 恢复到系统剪贴板，切回目标应用按 Ctrl + V。
  改查、清空或重新打开后，请等新列表出现再选。读取失败时点“重试”，旧记录不会被恢复。
  快速搜索会在确认窗口获得前台和键盘焦点后显示历史。系统拒绝激活或切到其他应用时，
  浮窗会收起。需要时可从托盘重新打开。
  不会自动向其他窗口发送按键。若快捷键不可用，从托盘进入搜索，或在偏好设置更改组合。
- 暂停后再恢复不会补录期间的内容。重启沿用选择，跳过启动时已有内容。
  启用时能确认剪贴板为空，第一次新复制即可采集。启动、启用、恢复或更改排除规则时，
  若剪贴板正被占用、无法确认初始状态，或之后丢失序号，应用会跳过首次能确认写入完成的值。
  如果新内容未出现，请再复制一次。正常采集期间短暂占用会在后续轮询时重试。
  如果来源应用还在准备文本，暂停采集或更改排除规则会立即生效。旧请求返回的文本会被丢弃。
  手动恢复时若提示剪贴板正被占用，请稍后重新操作。程序不会排队写入。
  普通文本会归一化换行和重复的横向空白。连续相同内容会合并，快速搜索最多列 20 条。
  历史每页 50 条。列表只预览前 8,192 个字符，恢复使用完整记录。
- 单条移除或“清空历史”会移入回收站，可还原。回收站列出最近 500 条，最多保留 7 天。
  永久删除和清空回收站无法在应用内撤回，不保证擦除磁盘、备份或系统剪贴板中的副本。

## 隐私与限制

- 数据位于 `%LOCALAPPDATA%\com.clipriva.desktop.windows-preview\`，
  包括未加密的 clipriva.sqlite3、SQLite 辅助文件、实例锁与 WebView2 配置。
  默认保留 30 天或最多 5,000 条，重点保护本机账号和备份。过滤器只识别部分敏感格式，
  处理密码或机密材料前请暂停。Windows 自身的剪贴板历史、云剪贴板和其他程序由系统单独管理。
- 进程排除按剪贴板所有者的可执行文件名匹配，忽略大小写和 .exe 后缀。配置后无法识别
  来源会保守跳过。代理进程可能遮蔽真正来源，不能据此保证安全。仅保存排除配置，
  不保存每条记录的来源名称或完整路径。
- 短时占用会重试，极快连续复制可能漏掉中间项。仅收录 Unicode 文本，跳过已识别的
  富文本、文件、图片和隐私标记。文本上限 256 KiB，网址和颜色上限分别为 8 KiB 和 1 KiB。
  不支持直接粘贴、OCR、Local Link、账号、自动化命令行或开机启动。
- 这是离线纯文本预览，不代表 macOS 功能已全量移植。应用无账号、同步、遥测或联网服务。
  WebView2 和 Windows 的维护及联网行为由系统策略管理。

## English quick start

Unsigned Windows 11 x64 preview, Simplified Chinese UI. Verify the SHA-256, extract the ZIP
and run ClipRiva.exe with WebView2 Runtime installed. Select 启用采集 to opt in. Only new
plain text is collected. Press Ctrl + Shift + Space for Quick Paste, search, select a row
and press Enter to restore it. Wait for new results after changing or clearing a search.
If a read fails, choose 重试 to retry. Paste manually with Ctrl + V. Use the tray to open, pause
or quit. Change a conflicting shortcut under 偏好设置. Closing the window keeps the tray active.
A second launch exits quietly while the profile is locked. Open the running instance from the tray.

A verified empty clipboard allows the first new copy. If the clipboard is busy or its
state is uncertain at startup, opt-in, resume or an exclusion change, the app skips the
first completed value it can verify. Copy again if needed. During normal capture, a busy
read is retried on a subsequent poll. Pausing or changing exclusions while a source
is preparing text discards the pending result. If a restore reports a busy clipboard,
try again later. ClipRiva never queues a delayed restore.

Local SQLite history is unencrypted. Pause before copying secrets. Exclusions check the
clipboard owner, which may be a broker. Unknown owners are skipped when exclusions are set.
Deletion moves records to the recycle bin for up to seven days. Permanent deletion is not
secure erasure. Back up the entire data folder above after quitting before updating.
See the included license, trademark policy, notices and dependency attributions.
