extension-name = 脚本
setting-script-roots-title = 文件夹
setting-script-roots-description = 在这些文件夹中查找 PowerShell、Python、JavaScript 和 Shell 脚本。
group-search-locations = 搜索位置

action-run = 运行

error-apply-configuration = 无法应用脚本设置。

error-read-catalog = 无法读取脚本列表。
error-script-unavailable = 此脚本不可用，请检查脚本文件。
error-invalid-host-response = 无法确认脚本是否已运行。请先检查，避免重复运行。
error-discovery = 无法扫描脚本，请检查脚本设置中的文件夹。
error-unsupported-protocol = 脚本扩展不支持请求的扩展协议。
error-not-initialized = 脚本扩展尚未初始化。
error-unsupported-message = 脚本扩展收到了不支持的请求。

error-host-service = { $outcome ->
    [cancelled] 脚本操作已取消，尚未执行。
    [rejected] Nanika 拒绝了此脚本操作。
   *[failed] 脚本操作失败。
    [unconfirmed] 无法确认脚本是否已启动，请先检查，避免重复运行。
    }
