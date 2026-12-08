import { expect, test } from "vitest";

import type { Element } from "hast";

import { parseMarkdown } from "../../src/markdown/parse";
import { analyzeTableColumns, compactTableColumns } from "../../src/markdown/table-columns";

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

    const withImage = _firstTable(
        "| Preview | Notes |\n|---|---|\n| ![x](https://example.com/a.png) | Long prose description that wraps normally. |"
    );
    expect(compactTableColumns(withImage)).toEqual([false, false]);
});

test("analyzeTableColumns allocates sublinear weights and minimum widths for mixed CJK prose tables", () =>
{
    const priorityTable = _firstTable([
        "| 优先级 | 接下来做什么 | 为什么适合你 |",
        "|---|---|---|",
        "| 1. 主刷穿越，做备用六连胸 | 留能穿、能配色的六连，进腐败之地赌 +2 插槽中持续时间宝石等级。保留身上这件，候选胸先在 PoB 里换上检查防御。 | 你的胸甲同时插了 21 级腐化潮和 21 级收割·屠戮，两颗都吃这条 +2。但旧胸还给了 +2% 最大火抗、三抗、7% 攻击格挡，一件底子太差的 +2 胸可能只适合打王换装。 |",
        "| 2. 副手练赋予，目标 4 级 | 胸里现在是 3 级，副手已有一颗 1 级。把副手那颗练到 3 级再瓦，有多余副本就替换副手重复练的雷霆之捷。 | 这是最干净的伤害升级：同一孔位让两个主技能各升一级，不动抗性、保留或格挡。你主技能本身已经是 21 级，胸甲和赋予才是下一档宝石等级的来源。 |"
    ].join("\n"));

    const layout = analyzeTableColumns(priorityTable);
    expect(layout).toHaveLength(3);
    expect(layout.every(column => !column.compact)).toBe(true);
    expect(layout[0]?.weightPercent).toBeGreaterThanOrEqual(18);
    expect(layout[0]?.minWidthEm).toBeGreaterThanOrEqual(9.5);
    const totalWeight = layout.reduce((sum, column) => sum + (column.weightPercent ?? 0), 0);
    expect(Math.abs(totalWeight - 100)).toBeLessThanOrEqual(0.3);
});

test("analyzeTableColumns reserves space for compact columns without forcing single prose weights", () =>
{
    const patchTable = _firstTable([
        "| 补丁 | 主要改动 | 实际影响 |",
        "|---|---|---|",
        "| **3.30.0b** | Covetous Shrine 不再让玩家承受额外伤害 | 移掉一个额外受伤来源，没有全面提升掉落 |",
        "| **Hotfix 1** | 修复 Damage taken Recouped as Life 完全不恢复生命 | 依赖 Recoup 的角色之前确实存在防御失效 |"
    ].join("\n"));

    const patchLayout = analyzeTableColumns(patchTable);
    expect(patchLayout[0]).toEqual({ compact: true });
    expect(patchLayout[1]?.minWidthEm).toBeGreaterThanOrEqual(8.5);
    expect(patchLayout[2]?.minWidthEm).toBeGreaterThanOrEqual(8.5);
    const proseSum = (patchLayout[1]?.weightPercent ?? 0) + (patchLayout[2]?.weightPercent ?? 0);
    expect(proseSum).toBeLessThan(100);
    expect(proseSum).toBeGreaterThan(50);

    const twoColumn = _firstTable([
        "| # | 更新内容 |",
        "|---|---|",
        "| 1 ★ | 低阶地图中的瓦尔容器不再掉落腐化 T16，改为匹配当前地图阶级。 |"
    ].join("\n"));
    const twoLayout = analyzeTableColumns(twoColumn);
    expect(twoLayout[0]).toEqual({ compact: true });
    expect(twoLayout[1]?.compact).toBe(false);
    expect(twoLayout[1]?.minWidthEm).toBeGreaterThanOrEqual(8.5);
    expect(twoLayout[1]?.weightPercent).toBeUndefined();
});
