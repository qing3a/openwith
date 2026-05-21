# OpenWith Harness UI 设计规范

本文档定义 OpenWith Harness 项目的 UI 配色规范和终端兼容性处理。

---

## 配色系统

### 颜色 Token 设计

参考 [cc-haha color.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/components/design-system/color.ts)：

颜色 Token 是语义化的命名，映射到实际颜色值：

```typescript
// 颜色 token 类型
type ColorToken =
  | 'claude'           // 品牌橙
  | 'permission'       // 权限蓝
  | 'autoAccept'       // 自动接受紫
  | 'planMode'         // 计划模式青
  | 'success'          // 成功绿
  | 'error'            // 错误红
  | 'warning'          // 警告黄
  | 'diffAdded'        // 添加行背景
  | 'diffRemoved'      // 删除行背景
  | 'text'             // 主文本
  | 'inactive'         // 不活跃文本
```

### 主题感知颜色函数

```typescript
import chalk from 'chalk'

type ThemeName = 'light' | 'dark'

// 主题配置
const themes: Record<ThemeName, ThemeColors> = {
  light: {
    text: 'rgb(0,0,0)',
    inactive: 'rgb(102,102,102)',
    success: 'rgb(44,122,57)',
    error: 'rgb(171,43,63)',
    // ...
  },
  dark: {
    text: 'rgb(255,255,255)',
    inactive: 'rgb(153,153,153)',
    success: 'rgb(78,186,101)',
    error: 'rgb(255,107,128)',
    // ...
  }
}

// 主题感知颜色函数
export function color(
  c: ColorToken | string | undefined,
  theme: ThemeName
): (text: string) => string {
  return (text: string) => {
    if (!c) return text

    // 原始颜色值直接使用
    if (c.startsWith('rgb(') || c.startsWith('#') || c.startsWith('ansi256(')) {
      return colorize(text, c, 'foreground')
    }

    // Token 名称查表
    return colorize(text, themes[theme][c as keyof ThemeColors], 'foreground')
  }
}
```

---

## 终端兼容性处理

参考 [cc-haha colorize.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/ink/colorize.ts)：

### 问题背景

- **xterm.js (VS Code, Cursor, code-server)** 支持 truecolor，但 chalk 的 `supports-color` 无法识别 `TERM_PROGRAM=vscode`
- **tmux** 正确解析 truecolor SGR，但客户端转发时可能丢失背景色

### 解决方案

```typescript
import chalk from 'chalk'

// 检测环境
const isVSCode = process.env.TERM_PROGRAM === 'vscode'
const isTmux = !!process.env.TMUX
const hasColorterm = process.env.COLORTERM === 'truecolor'

/**
 * xterm.js truecolor 增强
 *
 * VS Code 终端设置 COLORTERM=truecolor，但 chalk.level 可能仍为 2。
 * 升级到 3 以支持完整的 rgb() truecolor。
 */
function boostChalkLevelForXtermJs(): boolean {
  if (isVSCode && chalk.level === 2) {
    chalk.level = 3
    return true
  }
  return false
}

/**
 * tmux truecolor 降级
 *
 * tmux 正确解析 truecolor，但默认不转发到外部终端。
 * 降级到 256 颜色以确保正确显示。
 */
function clampChalkLevelForTmux(): boolean {
  // 用户可通过环境变量跳过降级
  if (process.env.CLAUDE_CODE_TMUX_TRUECOLOR) return false

  if (isTmux && chalk.level > 2) {
    chalk.level = 2
    return true
  }
  return false
}

// 模块加载时初始化
const CHALK_BOOSTED_FOR_XTERMJS = boostChalkLevelForXtermJs()
const CHALK_CLAMPED_FOR_TMUX = clampChalkLevelForTmux()
```

### 初始化时机

```typescript
// 在应用启动早期初始化（在任何 chalk 输出之前）
function initializeColorSupport() {
  boostChalkLevelForXtermJs()
  clampChalkLevelForTmux()
}

// 使用环境变量覆盖
// CLAUDE_CODE_TMUX_TRUECOLOR=1  // 强制 tmux 使用 truecolor
// NO_COLOR=1                      // 禁用所有颜色
// FORCE_COLOR=0                   // 禁用所有颜色
```

---

## 颜色输出函数

参考 [cc-haha colorize.ts](file:///C:/Users/Administrator/Desktop/cc-haha-main/src/ink/colorize.ts)：

### 核心 colorize 函数

```typescript
type ColorType = 'foreground' | 'background'

export function colorize(
  str: string,
  color: string | undefined,
  type: ColorType
): string {
  if (!color) return str

  // ANSI 16 色
  if (color.startsWith('ansi:')) {
    const value = color.substring('ansi:'.length)
    switch (value) {
      case 'black': return type === 'foreground' ? chalk.black(str) : chalk.bgBlack(str)
      case 'red': return type === 'foreground' ? chalk.red(str) : chalk.bgRed(str)
      case 'green': return type === 'foreground' ? chalk.green(str) : chalk.bgGreen(str)
      case 'yellow': return type === 'foreground' ? chalk.yellow(str) : chalk.bgYellow(str)
      case 'blue': return type === 'foreground' ? chalk.blue(str) : chalk.bgBlue(str)
      case 'magenta': return type === 'foreground' ? chalk.magenta(str) : chalk.bgMagenta(str)
      case 'cyan': return type === 'foreground' ? chalk.cyan(str) : chalk.bgCyan(str)
      case 'white': return type === 'foreground' ? chalk.white(str) : chalk.bgWhite(str)
      case 'blackBright': return type === 'foreground' ? chalk.blackBright(str) : chalk.bgBlackBright(str)
      case 'redBright': return type === 'foreground' ? chalk.redBright(str) : chalk.bgRedBright(str)
      case 'greenBright': return type === 'foreground' ? chalk.greenBright(str) : chalk.bgGreenBright(str)
      case 'yellowBright': return type === 'foreground' ? chalk.yellowBright(str) : chalk.bgYellowBright(str)
      case 'blueBright': return type === 'foreground' ? chalk.blueBright(str) : chalk.bgBlueBright(str)
      case 'magentaBright': return type === 'foreground' ? chalk.magentaBright(str) : chalk.bgMagentaBright(str)
      case 'cyanBright': return type === 'foreground' ? chalk.cyanBright(str) : chalk.bgCyanBright(str)
      case 'whiteBright': return type === 'foreground' ? chalk.whiteBright(str) : chalk.bgWhiteBright(str)
    }
  }

  // Hex 颜色
  if (color.startsWith('#')) {
    return type === 'foreground'
      ? chalk.hex(color)(str)
      : chalk.bgHex(color)(str)
  }

  // ANSI 256 色
  if (color.startsWith('ansi256(')) {
    const value = Number(color.match(/ansi256\((\d+)\)/)?.[1])
    return type === 'foreground'
      ? chalk.ansi256(value)(str)
      : chalk.bgAnsi256(value)(str)
  }

  // RGB 颜色
  if (color.startsWith('rgb(')) {
    const [r, g, b] = color.match(/\d+/g)!.map(Number)
    return type === 'foreground'
      ? chalk.rgb(r, g, b)(str)
      : chalk.bgRgb(r, g, b)(str)
  }

  return str
}
```

### 文本样式函数

```typescript
interface TextStyles {
  bold?: boolean
  dim?: boolean
  italic?: boolean
  underline?: boolean
  inverse?: boolean
  strikethrough?: boolean
  color?: string
  backgroundColor?: string
}

export function applyTextStyles(text: string, styles: TextStyles): string {
  let result = text

  // 应用顺序：text modifiers → foreground → background
  // chalk 后调用的成为外层包装

  if (styles.strikethrough) result = chalk.strikethrough(result)
  if (styles.underline) result = chalk.underline(result)
  if (styles.italic) result = chalk.italic(result)
  if (styles.bold) result = chalk.bold(result)
  if (styles.dim) result = chalk.dim(result)
  if (styles.color) result = colorize(result, styles.color, 'foreground')
  if (styles.backgroundColor) result = colorize(result, styles.backgroundColor, 'background')

  return result
}
```

---

## CLI 输出组件

### 终端输出基类

```typescript
export abstract class TerminalComponent {
  protected theme: ThemeName = 'light'

  constructor(theme: ThemeName = 'light') {
    this.theme = theme
  }

  abstract render(): string

  protected c(token: ColorToken): string {
    return color(token, this.theme)
  }

  protected cText(text: string, token: ColorToken): string {
    return this.c(token)(text)
  }
}
```

### 进度条组件

```typescript
export class ProgressBar extends TerminalComponent {
  constructor(
    private current: number,
    private total: number,
    options: { width?: number; fill?: string; empty?: string } = {}
  ) {
    super()
    this.width = options.width ?? 40
    this.fill = options.fill ?? '█'
    this.empty = options.empty ?? '░'
  }

  render(): string {
    const ratio = Math.min(this.current / this.total, 1)
    const filled = Math.round(ratio * this.width)
    const empty = this.width - filled

    return [
      this.cText('[')('bracket'),
      this.cText(this.fill.repeat(filled))('success'),
      this.cText(this.empty.repeat(empty))('inactive'),
      this.cText(']')('bracket'),
      ` ${Math.round(ratio * 100)}%`
    ].join('')
  }
}
```

### 表格组件

```typescript
export class Table extends TerminalComponent {
  constructor(
    private headers: string[],
    private rows: string[][]
  ) {
    super()
  }

  render(): string {
    const colWidths = this.headers.map((h, i) =>
      Math.max(h.length, ...this.rows.map(r => r[i]?.length ?? 0))
    )

    const renderRow = (cells: string[], isHeader: boolean) => {
      return cells.map((cell, i) => cell.padEnd(colWidths[i])).join(' │ ')
    }

    const separator = colWidths.map(w => '─'.repeat(w)).join('─┼─')

    return [
      renderRow(this.headers, true),
      separator,
      ...this.rows.map(row => renderRow(row, false))
    ].join('\n')
  }
}
```

---

## 环境变量

| 变量 | 说明 | 默认值 |
|-----|------|-------|
| `NO_COLOR` | 禁用所有颜色输出 | - |
| `FORCE_COLOR` | 强制颜色输出：`0` 禁用，`1` 启用 | - |
| `COLORTERM` | 终端色彩能力：`truecolor` = 24 位 | - |
| `TERM_PROGRAM` | 终端程序：`vscode`, `iTerm.app` | - |
| `TMUX` | tmux 会话标识（非空 = 在 tmux 中） | - |
| `HARNESS_TMUX_TRUECOLOR` | 强制 tmux 使用 truecolor | `false` |

---

## 最佳实践

### 1. 颜色使用原则

- 使用语义化 Token 而非硬编码颜色值
- 确保 Light/Dark 主题都有足够的对比度
- 避免仅依赖颜色传递信息（添加图标或文字）

### 2. 终端兼容检查清单

```typescript
// 在应用入口点调用
function checkTerminalCapabilities() {
  if (process.env.NO_COLOR || process.env.FORCE_COLOR === '0') {
    chalk.level = 0
    return
  }

  initializeColorSupport()

  console.log(`Color support: level ${chalk.level}`)
  if (CHALK_BOOSTED_FOR_XTERMJS) console.log('  - Boosted for xterm.js')
  if (CHALK_CLAMPED_FOR_TMUX) console.log('  - Clamped for tmux')
}
```

### 3. 测试建议

- 在 VS Code 终端测试
- 在 iTerm2 中测试
- 在 tmux 会话中测试
- 在普通终端中测试
- 验证 `NO_COLOR=1` 确实禁用颜色
