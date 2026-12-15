extension-name = 脚本
setting-script-roots-title = 文件夹
setting-script-roots-description = 在这些文件夹中查找 PowerShell、Python、JavaScript 和 Shell 脚本。
group-search-locations = 搜索位置

action-run = 运行

error-apply-configuration = 无法应用脚本设置。
error-invalid-configuration = 脚本设置无效，请修正标红项。

error-read-catalog = 无法读取脚本目录。
error-script-unavailable = 此脚本不可用，请检查脚本文件。
error-invalid-host-response = 宿主返回了非预期响应，请核对脚本是否已运行。
error-discovery = 无法发现脚本，请检查配置的文件夹。
error-unsupported-protocol = 脚本扩展不支持请求的扩展协议。
error-not-initialized = 脚本扩展尚未初始化。
error-unsupported-message = 脚本扩展收到了不支持的请求。

error-host-service = { $outcome ->
    [cancelled] 脚本操作在受理前已取消。
    [rejected] 宿主拒绝了此脚本操作。
   *[failed] 脚本操作失败。
    [unconfirmed] 无法确认脚本是否已启动，请先检查避免重复运行。
    }
