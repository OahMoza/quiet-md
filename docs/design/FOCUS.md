# 键盘焦点

照 Radix（shadcn 底下那层）的行为做：用键盘能走到每个控件、看得见焦点在哪、弹出层接住焦点再还回来。代码在 `src/design/focus.rs`（共用机制）、`src/design/menu.rs`（菜单的键盘）、`src/regions.rs`（窗口分区）。

## 焦点环（`:focus-visible`）

- 最近一次输入是按键时，有焦点的控件显示焦点环；鼠标一按就藏起来（`focus::root` 在窗口根上记）。GPUI 自带的 `last_input_was_keyboard` 鼠标一动就变，浏览器的 `:focus-visible` 要等点击，所以自己记。
- 外观：控件外面 3pt 的 `ring/50` 空心圆角框（`focus::ring`），描边控件的边同时换成 `ring`。GPUI 的扩散阴影会把透明底控件整块涂灰，所以画成叠在上面的一圈。
- 鼠标点按钮不把焦点拿走（macOS 和 Safari 的做法）：正在写的文档点顶栏按钮，光标还在原处。键盘用 Tab 走到按钮上，↩ 或空格点它（GPUI 自带的键盘点击，松键时触发）。

## Tab 顺序

- 窗口根（`focus::root`）接住没人用的 Tab / ⇧Tab，按绘制顺序走：侧栏、顶栏、正文。编辑器自己用 Tab（缩进），表格用 Tab 在单元格之间走，带 `tab_events` 的输入框自己处理；这些地方的 Tab 不会被拿走。
- 进 Tab 顺序的：`Button`、`Toggle`、`Swatch`（都不含禁用的）、挂了 `on_change` 的 `Slider`、`TextField`、编辑器本身；键盘菜单里的行只用方向键走，不在 Tab 顺序里。
- 一组单选（`ToggleGroup`，照 Radix 的 RovingFocusGroup）只占一个 Tab 停靠点：按下的那个，没有就第一个。← → ↑ ↓ 在组内绕圈走，Home / End 到两头，↩ / 空格按下；`on_move` 的组（RadioGroup，画板工具栏）方向键走到哪个就选哪个。焦点句柄由组持有（`focus::control_with`）。
- `Slider`（`on_change`）：← ↓ / → ↑ 一步、⇧ 加方向键和 PageUp / PageDown 十步、Home / End 到两端（Radix Slider）；焦点环画成滑块的光晕。

## 对话框（focus trap）

- `Dialog::keys(&DialogFocus, …)`：对话框打开时把焦点拿过来，画出来以后交给标了 `autofocus` 的控件，没有就给第一个控件（Radix Dialog）；关上时还给原来的地方（期间别处拿走了就不还）。Tab / ⇧Tab 只在框里循环（`focus::trap`，用 vendor 补丁 0093 的 `Window::tab_stops`）。
- 确认框（`Confirm`）焦点先落在动作按钮上（`Button::autofocus`），↩ 和以前一样执行；Tab 到「取消」再按 ↩ 就是取消。规则是 `focus::on_button`：焦点在按钮上时 ↩ 归那个按钮，不归对话框的默认动作。

## 菜单（`Popover::keyboard`）

- 用键盘打开（触发按钮上按 ↩ / 空格）：焦点落在第一行；用鼠标打开：焦点在菜单上，按 ↓ 到第一行。正文或输入框有光标时，鼠标打开的菜单不抢焦点（编辑器里的按键照旧）。
- ↑ ↓ Home End 在可用的行之间走（跳过禁用行，到头绕回）；字母跳到下一个以它开头的行（1 秒内连着打算前缀）；↩ / 空格点当前行；Tab 不动。
- 子菜单：→ 打开（行要给 `MenuItem::opens`），焦点落在子菜单第一行；← 或 Esc 关子菜单、焦点回到那一行。
- Esc 关菜单（`keyboard` 的参数），焦点回到打开它的按钮。菜单是直接不画了，焦点掉在空处时窗口的 `on_focus_lost` 调 `focus::restore`，按记下的来处还回去。
- 斜杠菜单、@ 提及这类边打字边选的菜单不用它，焦点留在编辑器里，各自的 ↑ ↓ ↩ 照旧。

## 画板（`src/board/chrome/`）

- 画布本身是 Tab 停靠点，Tab 从画布往后走：主菜单、锁定、工具（一组 `ToggleGroup`，方向键直接换工具，焦点留在工具栏）、更多工具、属性面板（每组选项一个停靠点，方向键直接选；颜色色块、操作按钮各一个；不透明度滑块）。
- 更多工具、主菜单、右键菜单是键盘菜单；帮助和「清除画布」确认用 `Dialog::keys`，确认框是删除类，焦点先落在「取消」上（ad71d0c8）。
- 颜色选择器、端点选择器打开时接住按键（`key_context` 分别是 `ColorPicker`、`IconPicker`），关上时 `focus::took` 记的来处还回去。颜色选择器照上游 `keyboardNavHandlers.ts`：Tab 在分区间走，方向键在分区里走并直接选色，字母 / 数字热键照旧。
- 控件、菜单、对话框、选择器有焦点时，画板自己的 Esc、方向键、↩ 和字母键都让开（`keys.rs` 的谓词、字母键只在画布有焦点时处理）；控件上按 Esc 关掉打开的弹层，没有弹层就回到画布。

## 窗口分区（`regions.rs`）

- F6 / ⇧F6：侧栏 → 顶栏（文档页才有）→ 正文 → 侧栏，落在该区第一个控件上；正文是文档时回到原来的光标。专注模式只剩正文。快捷键在设置里可以改（「焦点移到下一个 / 上一个区域」）。
- 侧栏或顶栏里按 Esc（没别的东西用它时）：回到文档的光标。
- 编辑器里只拿走 F6，Esc、Tab、Vim 的按键都还是编辑器的。
