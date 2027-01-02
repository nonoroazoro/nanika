settings-general = 通用
settings-launcher = 启动器
settings-open-launcher = 打开启动器
settings-hide-on-blur = 失去焦点时隐藏
settings-appearance = 外观
settings-theme = 主题
settings-theme-system = 跟随系统
settings-theme-light = 浅色
settings-theme-dark = 深色
settings-language = 语言
settings-language-system = 跟随系统
settings-startup = 启动
settings-launch-at-login = 登录时启动
settings-launch-at-login-description = 登录后自动启动 Nanika。
settings-startup-approval = 开启后，请在系统设置中允许 Nanika 登录时启动。
settings-startup-repair = 开启后，Nanika 会尝试恢复登录时自动启动。
settings-about = 关于
tray-open = 打开 Nanika
tray-quit = 退出
settings-window-title = Nanika 设置
native-add-folder = 添加文件夹
settings-enable-extension = 启用{ $name }
settings-enable-extension-title = 启用扩展
settings-commands = 命令
settings-commands-filter = 筛选命令…
settings-commands-filter-label = 筛选命令
settings-commands-filter-clear = 清除筛选
settings-commands-empty = 没有匹配的命令
settings-commands-enabled-count = { $enabled } / { $total }
settings-command-show-label = 在启动器中显示{ $name }
settings-command-show-hint = 在启动器中显示
settings-command-confirm = 二次确认
settings-command-confirm-label = 「{ $name }」的二次确认
settings-command-confirm-hint = 执行此命令前再次询问
confirmation-dont-ask-again = 不再询问
settings-advanced = 高级设置
settings-advanced-customized = 已自定义 { $count } 项
settings-hint-label = { $title }详情
settings-error-label = { $title }错误
extension-menu-label = { $name }菜单
localization-load-failed = 无法加载翻译。
action-retry = 重试

settings-progress-units = { $label }：{ $completed } / { $total }
settings-progress-updating = 正在更新{ $label }

error-configuration-save-failed = 更改未保存，也未生效。
error-configuration-applied-not-saved = 更改已生效，但未能保存。
error-configuration-unavailable = 扩展暂时不可用，更改未保存。
error-configuration-unconfirmed-not-saved = 更改未保存，请检查是否已生效。
error-configuration-saved-not-applied = 更改已保存，但未生效。
notification-dismiss = 关闭通知

validation-unknown-setting = 未知设置。
validation-whole-number = 请输入整数。
validation-integer-minimum = 请输入不小于 { $value } 的整数。
validation-integer-maximum = 请输入不大于 { $value } 的整数。
validation-integer-multiple = 请输入 { $value } 的整数倍。
validation-integer-limit = 请输入上限或选择「无限制」。
validation-text-required = 请输入文本。
validation-text-bytes = 请输入不超过 { $value } 个 UTF-8 字节的文本。
validation-boolean-required = 请选择开启或关闭。
validation-array-required = 请输入列表。
validation-array-length = 最多可添加 { $value } 项。
validation-object-required = 请输入对象。
validation-entry = 第 { $index } 个条目
validation-field = { $field }：{ $error }
settings-limit-finite-label = { $label }：使用上限 { $value }
settings-limit-finite-title = 设置上限
settings-limit-unlimited-label = { $label }：无限制
settings-limit-unlimited-title = 无限制
settings-array-entry-label = { $label }，第 { $index } 个条目
settings-array-remove-label = 移除{ $label }的第 { $index } 个条目
settings-array-remove = 移除
settings-array-add = 添加条目
settings-array-show-more = 显示更多（{ $count }）
settings-array-count = { $count } / { $maximum }
settings-object-include = 包含
settings-object-include-label = 包含{ $field }
settings-object-field-label = { $label }，{ $field }

settings-title = 设置
settings-navigation = 设置导航
settings-content = 设置内容
settings-loading = 正在加载设置…
settings-search = 搜索设置
settings-search-placeholder = 搜索
settings-search-clear = 清除搜索
settings-search-results = 设置搜索结果
settings-sections = 设置分类
settings-search-empty = 没有匹配的设置
settings-search-count = { $count } 个结果
settings-extensions = 扩展
settings-about-description = 管理你的应用、命令和扩展。
settings-app-information = 应用信息
settings-version = 版本
window-controls = 窗口控制
window-minimize = 最小化
window-maximize = 最大化
window-restore = 还原
window-close-settings = 关闭设置
settings-folder-add = 添加文件夹
settings-folder-remove = 移除文件夹
settings-shortcut-setup = 随时唤起 Nanika
settings-shortcut-instructions = 使用推荐的快捷键，或点击上方录制自己的快捷键。
settings-shortcut-selected = 点击「开始吧」后，就能用这组快捷键打开 Nanika。
settings-shortcut-conflict = 请换一个快捷键，或清空快捷键后继续。
settings-shortcut-start = 开始吧
settings-shortcut-clear = 清空快捷键
settings-shortcut-restore = 恢复快捷键
settings-shortcut-empty = 未设置快捷键
settings-shortcut-tray = { $platform ->
    [macos] 点击菜单栏中的 Nanika 图标即可打开启动器。
   *[windows] 点击系统托盘中的 Nanika 图标即可打开启动器。
    }
settings-shortcut-label = 打开启动器的快捷键
settings-shortcut-recording = 按下新的快捷键…
settings-shortcut-recording-hint = 同时按下组合键，按 Esc 取消录制。
settings-shortcut-modifiers = { $platform ->
    [macos] 请同时按下 Control、Option 或 Command 与另一个键。
   *[windows] 请同时按下 Ctrl、Alt 或 Windows 键与另一个键。
    }
extension-state = { $state ->
    [disabled] 已停用
    [dormant] 按需启动
    [starting] 正在启动…
    [ready] 运行中
    [stopping] 正在停止…
   *[failed] 不可用
    }
launcher-label = Nanika 启动器
launcher-search = 搜索应用和命令
launcher-results = 搜索结果
launcher-searching = 正在搜索扩展…
launcher-searching-count = 正在搜索 { $count } 个扩展…
launcher-empty = 没有搜索结果
search-empty-description = 换个搜索词试试。
launcher-menu = Nanika 菜单
launcher-unavailable = 搜索暂不可用。
launcher-display-failed = 无法显示搜索结果。
actions-label = 操作
action-cancel = 取消
action-confirm = 确认
view-label = 扩展页面
view-back = 返回上一页
view-search = 搜索当前页面
view-content-filter = 内容筛选
view-details = 详情
view-items = 项目
view-loading-items = 正在加载项目…
view-items-load-failed = 无法加载项目。
view-text-content = 详情内容
view-text-load-more = 加载更多文本
view-files = 文件
view-file-collection = 文件集合
view-file-collection-label = 包含 { $count } 个项目的集合
view-file-count = { $count } 个项目
view-file-paths = { $count ->
    [one] 路径
   *[other] 路径
    }
view-files-more = 还有 { $count } 个文件

error-operation-extension-unavailable = 扩展暂时不可用，请重新打开扩展。
error-operation-cancelled = 请求已取消。
error-operation-extension-terminated = 扩展在响应前已停止。系统操作仍可能完成，请先检查结果再重试。
error-operation-extension-io = 无法连接到扩展，请重新打开扩展。
error-operation-extension-protocol = 扩展返回的内容有误，请重新打开扩展。
error-operation-text-read-failed = 无法加载更多文本。
error-operation-text-read-timeout = 加载文本超时。
error-operation-text-source-changed = 文本已更新，请稍等片刻，页面会自动刷新。
error-operation-invalid-text-read = 文本请求无效，请重新打开页面。
error-operation-session-unavailable = 当前窗口已失效，请重新打开 Nanika。
error-operation-runtime-unavailable = Nanika 还没准备好，请稍后重试。

error-operation-search-changed = 搜索结果已更新，请重新选择。
error-operation-action-unavailable = 操作已不可用，请重新打开菜单或页面。
error-operation-operation-pending = 另一项操作仍在运行。
error-operation-invocation-failed = 操作失败。
error-operation-navigation-failed = 无法打开或关闭当前页面。请重新打开 Nanika，检查操作是否已完成。
error-operation-view-operation-failed = 页面更新失败。

error-operation-invocation-unconfirmed = 操作可能已完成，请先检查结果再重试。
error-operation-settings-navigation-unsupported = 请在启动器中执行此操作。

error-operation-view-operation-unconfirmed = 操作可能已完成，请重新打开页面，检查结果后再重试。
error-operation-view-changed = 页面已更新，请在当前页面重试。
error-operation-view-interaction-unavailable = 当前页面不支持此操作，请重新打开页面。
error-operation-confirmation-changed = 页面已更新，请核对操作后再次确认。
error-operation-navigation-depth-reached = 打开的页面过多，请先返回上一页。
error-operation-cleanup-failed = 新页面也未能关闭。

error-operation-configuration-unconfirmed = 无法确认设置是否已更新。

error-operation-refresh-unconfirmed = 扩展已关闭，无法确认列表是否已刷新。
error-operation-host-services-unavailable = 系统服务不可用，部分扩展功能可能受限。
error-operation-extension-storage-unavailable = 无法加载扩展记录。
error-operation-extension-package-unavailable = 无法加载扩展包。
error-operation-extension-icon-unavailable = 无法加载扩展图标。
error-operation-extension-configuration-unavailable = 无法加载扩展设置。

error-operation-extension-exited = 扩展意外停止。
error-operation-extension-stop-unconfirmed = 扩展已退出，无法确认是否已正常停止。
error-operation-extension-still-stopping = 扩展正在停止，请稍后再启用。
error-operation-extension-registry-save-failed = 更改未保存，仍使用原来的设置。
error-operation-extension-lifecycle-unconfirmed = 无法确认操作结果，请检查扩展的当前状态。
error-operation-extension-lifecycle-failed = 无法启用或停用此扩展。
error-operation-catalog-retirement-failed = 无法移除此扩展的搜索结果。
error-operation-application-shutting-down = Nanika 正在退出。
error-lifecycle-restarting = 扩展失败，正在自动重启…
error-lifecycle-stopping = 重启后再次失败，正在停止…
error-lifecycle-restart-failed = 自动重启失败，请停用后重新启用。
error-lifecycle-restart-limit = 扩展重启后再次失败，请停用后重新启用。
error-lifecycle-recovery-stopped = 已停止自动恢复，详情如下。
error-lifecycle-original = 首次失败
error-lifecycle-restarted = 重启失败
error-lifecycle-stop = 恢复失败

error-configuration-rejected = 更改未被接受，未保存，也未生效。
error-configuration-unconfirmed = 无法确认更改是否已保存或生效，请检查当前设置。
error-operation-configuration-changed = 设置已更新，请重新打开菜单。
error-operation-configuration-property-unavailable = 此设置当前不可用。
error-operation-invalid-configuration = 请检查输入格式后重试。
error-operation-configuration-submission-failed = 无法更新设置，请重试。

error-operation-runtime-startup-failed = Nanika 无法启动。
error-operation-built-in-inventory-unavailable = 无法加载内置扩展。
error-operation-host-configuration-unavailable = 无法打开设置文件。
error-operation-extension-registry-unavailable = 无法读取扩展列表。
error-operation-host-storage-unavailable = 无法打开或更新数据库。
error-operation-search-unavailable = 无法启动搜索。
error-operation-startup-diagnostic-unavailable = 启动诊断不可用。
launcher-startup-recovery = 解决以下问题后重启 Nanika。
launcher-show-diagnostics = 查看诊断
launcher-hide-diagnostics = 隐藏诊断
launcher-loading-diagnostics = 正在加载诊断…
launcher-diagnostics = 启动诊断
launcher-no-diagnostics = 暂无其他诊断信息。
error-operation-invalid-search-request = 请检查搜索词后重试。
error-operation-search-query-too-long = 搜索词过长。
error-operation-search-submission-failed = 无法更新搜索。
error-operation-settings-search-failed = 无法搜索设置。
error-operation-settings-read-failed = 无法读取设置。
error-operation-settings-open-failed = 无法打开设置窗口。
error-operation-settings-ready-failed = 设置窗口更新失败。
error-operation-window-drag-failed = 无法移动窗口。
error-operation-window-minimize-failed = 无法最小化窗口。
error-operation-window-resize-failed = 无法调整窗口大小。
error-operation-window-close-failed = 无法隐藏窗口。
error-operation-startup-read-failed = 无法读取「登录时启动」的状态。
error-operation-startup-write-unconfirmed = 无法确认「登录时启动」是否已更改，请检查当前状态。
search-input-too-long = 最多支持 { $maximum } 个字符。
error-operation-invalid-host-preferences = 请检查启动器设置。
error-operation-invalid-shortcut = 快捷键无效，请换一个组合键。
error-operation-shortcut-registration-failed = 此快捷键不可用，可能已被其他应用占用。
error-operation-shortcut-release-failed = 原来的快捷键可能仍然有效，请检查快捷键设置。
error-operation-shortcut-cleanup-failed = 新的快捷键可能仍然有效，请检查快捷键设置。
error-operation-preferences-save-failed = 无法保存设置，请检查当前设置。
error-operation-preferences-rollback-failed = 无法恢复原来的设置，当前使用的设置可能与已保存的不同。
error-operation-preferences-confirmation-failed = 无法确认设置是否已保存，请检查当前设置。
error-operation-preferences-unconfirmed = 无法确认设置是否已更改，请检查当前设置。
error-operation-native-language-update-failed = 设置已保存，但菜单语言未更新，请重新选择语言。
error-operation-language-update-failed = 无法更新语言。
error-operation-directory-setting-unavailable = 此设置不再支持添加文件夹，请重新打开设置。
error-operation-directory-picker-failed = 无法打开文件夹选择窗口。
error-operation-directory-unavailable = 所选文件夹不可用，请选择其他文件夹。
error-operation-directory-path-invalid = 不支持此文件夹路径，请选择其他文件夹。
error-operation-shortcut-recording-failed = 无法切换快捷键录制状态，请重试。
error-operation-session-open-failed = 无法打开启动器，请重新打开 Nanika。
error-operation-search-acknowledgement-failed = 无法确认搜索结果是否已更新，请重新打开 Nanika。
error-operation-invalid-result-range = 无法显示这些搜索结果，请重新打开 Nanika。
error-operation-localization-busy = 正在加载翻译，请稍后重试。
error-operation-localization-scope-invalid = 翻译请求无效，请重新打开扩展。
error-operation-localization-resources-unavailable = 扩展无可用翻译，请检查扩展包。
error-operation-localization-package-changed = 翻译属于其他扩展包，请重新打开扩展。
error-operation-localization-instance-retired = 加载翻译时扩展已关闭，请重新打开扩展。
conversation-edit-title = 重命名对话
conversation-empty-title = 开始对话
conversation-role-user = 你
conversation-role-assistant = 助手
conversation-role-tool = 工具
conversation-role-system = 系统
conversation-newline = 换行

conversation-latest = 回到最新消息

quit-work-title = 任务仍在运行，是否退出？
quit-work-description = 继续运行可让任务完成。也可以停止任务并退出，已完成的更改会保留。
quit-work-stop = 停止任务并退出
quit-work-keep = 继续运行

conversation-working-label = 处理中

conversation-technical-details = 错误详情
conversation-copy-diagnostic = 复制诊断信息
conversation-diagnostic-copied = 已复制

conversation-navigation = 这次对话中的提问
conversation-filter-questions = 查找
conversation-no-questions = 没有匹配的提问


conversation-image-unavailable = 图片无法显示
conversation-code-copy = 复制
conversation-code-copied = 已复制
conversation-code-copy-failed = 无法复制代码。
conversation-link-open-failed = 无法打开链接。

conversation-activity = 执行记录
conversation-worked-for = 用时 { $seconds } 秒

composer-attach-files = 添加附件
error-operation-attachment-limit-exceeded = 一次最多可添加 16 个附件。
error-operation-attachment-not-file = 只能添加文件，不支持添加文件夹。
error-operation-attachment-symlink-unsupported = 不支持添加符号链接。
error-operation-attachment-too-large = 单个附件不能超过 64 MB。
error-operation-attachment-unavailable = 无法读取所选附件。

conversation-newer-questions = 较新的提问
conversation-older-questions = 较早的提问
conversation-commands = 命令
