extension-name = 计算器

action-copy-result = 复制结果

error-unsupported-protocol = 计算器不支持请求的扩展协议。
error-not-initialized = 计算器尚未初始化。
error-cancelled = 计算已取消。
error-unknown-action = 此结果或操作已不可用，请重新计算。
error-unsupported-message = 计算器收到了不支持的请求。

error-host-service = { $outcome ->
    [cancelled] 复制请求在受理前已取消。
    [rejected] 宿主拒绝了复制请求。
   *[failed] 复制失败。
    [unconfirmed] 复制结果未确认，请先检查剪贴板。
    }
