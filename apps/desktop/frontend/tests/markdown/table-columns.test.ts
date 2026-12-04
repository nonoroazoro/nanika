import { expect, test } from "vitest";

import type { Element } from "hast";

import { parseMarkdown } from "../../src/markdown/parse";
import { compactTableColumns } from "../../src/markdown/table-columns";

function _firstTable(markdown: string): Element
{
    const nodes = parseMarkdown(markdown, false);
    const table = nodes.find((node): node is Element => node.type === "element" && node.tagName === "table");
    if (!table)
    {
        throw new Error("Expected parsed table element");
    }
    return table;
}

test("compact index and badge columns stay single-line beside long prose columns", () =>
{
    const table = _firstTable([
        "| # | 更新内容 |",
        "|---|---|",
        "| 1 ★ | 低阶地图中的瓦尔容器不再掉落腐化 T16，改为匹配当前地图阶级。低图刷高阶地图的方式受影响。 |",
        "| 14 ★ | 穿越联盟神庙所有可升级房间均达到 T3 后，即使未完成 12 次穿越，也可直接开启或转成物品。 |"
    ].join("\n"));

    expect(compactTableColumns(table)).toEqual([true, false]);
});

test("compact columns work in any position while prose columns remain wrappable", () =>
{
    const patchTable = _firstTable([
        "| 补丁 | 主要改动 | 实际影响 |",
        "|---|---|---|",
        "| **3.30.0b** | Covetous Shrine 不再让玩家承受额外伤害 | 移掉一个额外受伤来源，没有全面提升掉落 |",
        "| **Hotfix 1** | 修复 Damage taken Recouped as Life 完全不恢复生命 | 依赖 Recoup 的角色之前确实存在防御失效 |"
    ].join("\n"));
    expect(compactTableColumns(patchTable)).toEqual([true, false, false]);

    const trailingBadge = _firstTable([
        "| 任务描述 | 状态 |",
        "|---|---|",
        "| 排查滚动条在窗口外拖拽时丢失捕获的问题并补充原生验证 | 进行中 |"
    ].join("\n"));
    expect(compactTableColumns(trailingBadge)).toEqual([false, true]);
});

test("multi-prose, single-column and media columns do not force nowrap", () =>
{
    const twoProse = _firstTable([
        "| 改动说明 | 影响范围 |",
        "|---|---|",
        "| 这里是一段超过单行紧凑阈值的较长中文描述内容 | 这里同样是一段较长的中文影响说明内容 |"
    ].join("\n"));
    expect(compactTableColumns(twoProse)).toEqual([false, false]);

    const singleColumn = _firstTable("| # |\n|---|\n| 1 ★ |");
    expect(compactTableColumns(singleColumn)).toEqual([false]);

    const withImage = _firstTable("| Preview | Notes |\n|---|---|\n| ![x](https://example.com/a.png) | Long prose description that wraps normally. |");
    expect(compactTableColumns(withImage)).toEqual([false, false]);
});
