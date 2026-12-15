import { expect, test } from "vitest";

import type { Element } from "hast";

import { parseMarkdown } from "../../src/markdown/parse";
import { analyzeTableColumns } from "../../src/markdown/table-columns";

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

    expect(analyzeTableColumns(table).map(column => column.compact)).toEqual([true, false]);
});

test("compact columns work in any position while prose columns remain wrappable", () =>
{
    const patchTable = _firstTable([
        "| 补丁 | 主要改动 | 实际影响 |",
        "|---|---|---|",
        "| **3.30.0b** | Covetous Shrine 不再让玩家承受额外伤害 | 移掉一个额外受伤来源，没有全面提升掉落 |",
        "| **Hotfix 1** | 修复 Damage taken Recouped as Life 完全不恢复生命 | 依赖 Recoup 的角色之前确实存在防御失效 |"
    ].join("\n"));
    expect(analyzeTableColumns(patchTable).map(column => column.compact)).toEqual([true, false, false]);

    const trailingBadge = _firstTable([
        "| 任务描述 | 状态 |",
        "|---|---|",
        "| 排查滚动条在窗口外拖拽时丢失捕获的问题并补充原生验证 | 进行中 |"
    ].join("\n"));
    expect(analyzeTableColumns(trailingBadge).map(column => column.compact)).toEqual([false, true]);
});

test("multi-prose, single-column and media columns do not force nowrap", () =>
{
    const twoProse = _firstTable([
        "| 改动说明 | 影响范围 |",
        "|---|---|",
        "| 这里是一段超过单行紧凑阈值的较长中文描述内容 | 这里同样是一段较长的中文影响说明内容 |"
    ].join("\n"));
    expect(analyzeTableColumns(twoProse).map(column => column.compact)).toEqual([false, false]);

    const singleColumn = _firstTable("| # |\n|---|\n| 1 ★ |");
    expect(analyzeTableColumns(singleColumn).map(column => column.compact)).toEqual([false]);

    const withImage = _firstTable(
        "| Preview | Notes |\n|---|---|\n| ![x](https://example.com/a.png) | Long prose description that wraps normally. |"
    );
    expect(analyzeTableColumns(withImage).map(column => column.compact)).toEqual([false, false]);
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
        "| **3.30.0b** | 修复若干已知报错 | 移掉一个额外受伤来源，同时整理了传送门触发条件、聊天频道同步与多阶段地图掉落异常问题，实际刷图收益与稳定性都会明显变化 |",
        "| **Hotfix 1** | 调整了宝石效果 | 依赖 Recoup 的角色之前确实存在防御失效，本次同步修正了多处触发顺序并补充了低阶词缀在复杂场景下的数值保护边界 |"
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

test("analyzeTableColumns leaves fitting balanced metric tables unweighted", () =>
{
    const metricTable = _firstTable([
        "| 地区 | 图表整体 WAU | 图表事件中 `tool_name` 含 `replay` 的 UV | 客户端执行过 `tea replay` 的 UV |",
        "| :--- | ---: | ---: | ---: |",
        "| CN | 3,359 | 0 | **30** |",
        "| SG | 975 | 0 | **22** |"
    ].join("\n"));

    const layout = analyzeTableColumns(metricTable);
    expect(layout.map(column => column.compact)).toEqual([true, true, false, false]);
    expect(layout.every(column => column.weightPercent === undefined)).toBe(true);
    expect(layout[2]?.minWidthEm).toBeGreaterThanOrEqual(8.5);
    expect(layout[3]?.minWidthEm).toBeGreaterThanOrEqual(8.5);
});

test("analyzeTableColumns includes inline code pill overhead in width estimation", () =>
{
    const plain = _firstTable([
        "| Label | Summary |",
        "|---|---|",
        "| A | x tool_name replay y |"
    ].join("\n"));
    const withCode = _firstTable([
        "| Label | Summary |",
        "|---|---|",
        "| A | x `tool_name` `replay` y |"
    ].join("\n"));

    const plainLayout = analyzeTableColumns(plain);
    const codeLayout = analyzeTableColumns(withCode);
    expect(codeLayout[1]?.minWidthEm).toBeGreaterThan(plainLayout[1]?.minWidthEm ?? 0);
});

test("analyzeTableColumns counts literal raw HTML tags instead of dropping their width", () =>
{
    const rawTagTable = _firstTable([
        "| A | B |",
        "|---|---|",
        "| 1 | <very-long-xml-tag-name-here> |"
    ].join("\n"));

    const layout = analyzeTableColumns(rawTagTable);
    expect(layout.map(column => column.compact)).toEqual([true, false]);
    expect(layout[1]?.minWidthEm).toBeGreaterThanOrEqual(8.5);
});
