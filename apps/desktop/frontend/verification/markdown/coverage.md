# Markdown coverage

Plain text, **bold**, *emphasis*, ~~deleted~~, `inline code`, and &amp; entities.

## CJK punctuation regression

**没有操作偏好的话，我偏向毒雨 Pathfinder；讨厌持续放技能就选 RF。**本季要积极打强化 Boss。

1. **开服前检查 PoB 的装备依赖。**把指定暗金、特殊珠宝、稀有词缀全部拿掉。
2. **剧情期先解决基础装备。**优先移动速度、主技能连线、生命和抗性。
3. **适量打新机制。**目标是拿实用奖励。
4. **进图先补生存。**元素抗性补到常规上限 75%。
5. **Atlas 先围绕当前装备缺口投入。**缺基础黄装考虑 Essence。

**中文「标点」**后续，*中文强调。*后续。**日本語。**続き。**한국어(괄호)**다음。

Escaped: \*\*literal stars\*\*. Code: `**not bold。**正文`.

## Lists and nesting

- First item
  - Nested **bold** item
- Second item

- [x] Completed task
- [ ] Open task

> A quote with **emphasis**.
>
> Second paragraph.

## Tables

| Left | Center | Right |
| :--- | :---: | ---: |
| **Alpha** | `inline` | 42 |
| 中文 | [Table link](__ASSET_ORIGIN__/opened?source=table) | 100 |

## Links

[Open default browser](__ASSET_ORIGIN__/opened?source=markdown "Browser acceptance")

[Reference link][reference]

<https://example.com> and https://example.org/path?q=1

[Unsafe script](javascript:alert(1)) and [Local file](file:///tmp/private.txt).

## Images

![Nanika fixture image](__ASSET_ORIGIN__/image.svg "Reserved image bounds")

[![Linked image](__ASSET_ORIGIN__/image.svg)](__ASSET_ORIGIN__/opened?source=image)

![Missing fixture image](__ASSET_ORIGIN__/missing.png)

## Code

```ts
const value = "**literal code**";
console.log(value);
```

```text
**中文标点。**must remain literal inside code.
<script>not executable</script>
```

    Indented code stays literal.

---

Raw HTML stays inert: <img src=x onerror="window.markdownExecuted=true">.

<script>window.markdownExecuted=true</script>

[reference]: https://example.net/reference "Reference title"

MARKDOWN_COVERAGE_COMPLETE
