extension-name = 剪贴板历史
error-text-read = 无法加载剪贴板文本。
setting-clipboard-syntax-highlighting-title = 语法高亮
setting-clipboard-syntax-highlighting-description = 在文本预览中高亮代码和 Markdown。
group-appearance = 外观
setting-clipboard-max-entries-title = 最多保留条数
setting-clipboard-max-entries-description = 设置这台设备最多保留多少条剪贴板记录。
group-history-retention = 保留期限和数量
setting-clipboard-max-age-days-title = 最长保留天数
setting-clipboard-max-age-days-description = 设置剪贴板记录在这台设备上保留多少天。
group-danger-zone = 删除历史记录
setting-clipboard-clear-description = 永久删除所有剪贴板记录。此操作无法撤销。
setting-clipboard-clear-button-label = 清空

action-copy = 复制到剪贴板
action-clipboard-clear-title = 清空历史记录
action-clipboard-clear-confirmation-title = 清空所有剪贴板记录？
action-clipboard-clear-confirmation-description = 所有剪贴板记录都将被永久删除。此操作无法撤销。

view-history-description = 搜索和复制剪贴板历史。
category-clipboard = 剪贴板
keyword-clipboard = 剪贴板
keyword-history = 历史
keyword-paste = 粘贴

view-search-placeholder = 搜索剪贴板历史
view-empty-title = 暂无剪贴板历史
view-empty-description = 复制的内容会显示在这里。
view-empty-filtered-title = 没有匹配的记录
view-empty-filtered-description = 换个搜索词或筛选条件试试。
filter-all = 所有类型
content-text = 文本
content-files = 文件
content-images = 图片
content-image = 图片
metadata-content-type = 内容类型
metadata-size = 大小

entry-image = 图片 { $width } × { $height }
entry-files = { $name }和另外 { $remaining } 个文件

error-clear-history = 无法清空剪贴板历史。
error-action-unavailable = 剪贴板操作已不可用，请重新打开剪贴板历史。
error-open-history = 无法打开剪贴板历史。

error-update-history = 无法更新剪贴板历史，仍显示之前的结果。
error-close-history = 无法关闭剪贴板历史。
error-history-changed = 剪贴板历史已更新，请重新打开。
error-history-interaction = 当前页面不支持此操作，请重新打开剪贴板历史。
error-copied-monitor-failed = 已复制，但 Nanika 未能跟踪这次更改。请检查剪贴板内容。

error-apply-configuration = 无法应用剪贴板历史设置。

error-unsupported-protocol = 剪贴板历史不支持请求的扩展协议。
error-not-initialized = 剪贴板历史尚未初始化。
error-unsupported-message = 剪贴板历史收到了不支持的请求。

error-host-service = { $outcome ->
    [cancelled] 复制请求已取消，尚未执行。
    [rejected] Nanika 拒绝了复制请求。
   *[failed] 复制失败。
    [unconfirmed] 无法确认是否已复制，请先检查剪贴板再重试。
    }
