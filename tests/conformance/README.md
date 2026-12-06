# Ktory 行为样例 v1

`cases/` 中的每个 UTF-8 JSON 文件是一个独立样例。以相对 `cases/` 的路径作为用例名，按路径排序发现文件。每个样例顺序执行自己的操作，比较每步的交付和操作后的状态。对 Ktory 语义的定义见[实现规格](../../docs/ktory-implementation_v1.md)，样例固定的是本次采集的实际行为。

## 输入

| 顶层字段 | 格式 |
| --- | --- |
| `version` | 必填，整数 `1`。 |
| `description` | 可选，人读说明。 |
| `script` / `scriptFile` | 二选一。内联剧本字符串，或相对仓库根目录的 `.ktr` 路径。文件必须在 `samples/` 或 `tests/conformance/scripts/` 内，使用 `/` 分隔，无空段、`.` 或 `..`。读取 UTF-8 文件时去掉 BOM，将 CRLF 转成 LF。内联字符串保留解码后的字符及换行。 |
| `tagDeclarations` | 可选，`ktory.tags.json` 对象，或同样路径规则下的 `.json` 文件。根对象为 `{"tags":{…}}`，标签可有 `summary`、`openArgs`、有序的 `params`，参数可有 `name`、`type`、`required`、`positional`、`summary`。只在 lint 使用。缺省时只运行剧本诊断。 |
| `config` | 可选，按下表设置。 |
| `steps` | 非空有序数组。每项含 `op`、该操作的参数及 `expect`。预期抛错时另加 `throws`。 |

`config` 可含以下字段。

| 字段 | 默认值与含义 |
| --- | --- |
| `entry` | null，从根节启动。非空字符串指定命名节。 |
| `primaryLanguage`、`secondaryLanguage` | null，分别未指定整场主／副偏好，由剧本基准、固定语言等规则解析。 |
| `conditionMode` | `askHost` 暂停并请求求值。`treatUnknownAsTrue` 将未知条件判真。`treatUnknownAsFalse` 将未知条件判假并报告警告。 |
| `variables` | 空对象。字符串到布尔值的字典，按键的 UTF-16 序数顺序设置，名称匹配忽略大小写。 |
| `instructionBudget`、`batchBudget`、`playheadBudget` | 分别为单次推进、单批调度的指令上限和活动播放头上限。默认分别为 10000、10000、128，均为整数。 |
| `presentation` | 缺省时无推进控制器。`single` 启用单轨呈现策略，`multi` 启用管理 Main 的多轨呈现策略。显示寿命控制器独立可用。 |
| `autoStep` | `single` 模式默认 true。false 时策略只发推进请求，宿主另行提交 `step` 并设置下一拍。 |
| `autoAdvanceBudget` | 控制器单批自动推进上限，默认 64。 |

首次需要运行态的操作加载初始剧本，创建尚未启动的执行状态并应用配置。lint 无需创建会话。`start` 重开同一个已加载剧本，整场偏好以本次启动参数为准，宿主变量继续保留。成功的 `loadScript` 创建新的未启动状态、应用原样例配置、重建控制器，保留执行器已命名的令牌和快照。`loadScript` 语法失败时保留原执行状态，模拟先关闭再加载的宿主应先调用 `invalidateSession`。开局后每步只执行指定操作，包含显式的呈现同步及时间输入。

### 令牌与操作

所有表中列出的字段均位于该步对象内。`token` 可为 `"current"`，也可引用先前以 `saveToken` 保存的名称。名称在一个样例内唯一，`current` 是保留字。保存发生在操作后，缺省捕获 Main 当前令牌。可用 `tokenFrom: {"output": 0}` 捕获本步执行结果指定输出的令牌，或 `tokenFrom: {"delivery": 0}` 捕获本步呈现交付中的令牌。下标从 0 开始。时钟和求值操作只取令牌中的会话标识。

| `op` | 参数与效果 |
| --- | --- |
| `lint` | 检查当前已加载剧本，尚未加载时检查初始剧本。可用 `script` 或 `scriptFile` 临时指定来源。先读标签声明，再检查剧本。有声明诊断时以无声明方式分析剧本。声明和剧本诊断分别交付。 |
| `loadScript` | 提供新的 `script` 或 `scriptFile`，加载到同一测试序列，不执行第一拍。 |
| `start` | 可覆写 `entry`、`primaryLanguage`、`secondaryLanguage`。缺省沿用配置，显式 null 清空对应启动参数。从入口运行到首个停止点。 |
| `step` | 推进。可带 `token`。或仅给整数 `presentationId` 模拟同步旧接口。两者都省略时为无标识的同步输入。 |
| `choice` | `choice` 为字符串，按选项 ID、当前主位置标签或带方括号的标签匹配，忽略大小写。可带 `token`，或仅给 `presentationId`，默认同 `step`。提交本身就运行至下一停止点。 |
| `break` | 跳出最近的活动循环。可带 `token` 检查来源，省略为同步输入。 |
| `setLanguage`、`setSecondaryLanguage` | 分别给 `primaryLanguage` 或 `secondaryLanguage`，可为 null。可带 `token`。只检查其会话，仍有效的旧拍可更新语言。 |
| `setLanguages` | 一次更新 `primaryLanguage` 和 `secondaryLanguage`。两者均可为 null，可带 `token`。 |
| `setSectionLanguages`、`clearSectionLanguages` | 以 `section` 指定节（根节为 `root`）。设置时给 `primaryLanguage` 和可空 `secondaryLanguage`。清除时沿用剧本及整场设置。可带 `token`。 |
| `setVariable` | `name` 字符串、`value` 布尔值。对后续求值生效。已展示的菜单维持该次求值结果。 |
| `updateClocks` | `delta`（秒，默认 0）和可选的 `sourcePositions` 对象。键为来源名，值为有限数或 null。null 清除旧样本，缺键保留旧样本。原子提交后检查门控。零增量且无样本等同轮询。可带 `token`，省略使用当前会话。 |
| `publishClockPosition` | `source` 字符串和 `position` 有限数，单独推送一个样本并检查门控。可带 `token`，省略使用当前会话。 |
| `provideEvaluations` | `answers` 为当前一批请求编号的十进制字符串到布尔值的对象，可用 null 表达缺失答复。先验证会话和整批，再继续执行。可带 `token`，省略使用当前会话。 |
| `exportSnapshot` | `name` 为样例内唯一的快照名称。执行器保存本次导出的原始快照，结果同时记录其规范化对象。 |
| `restoreSnapshot` | 以 `name` 读取之前保存的原始快照并恢复到当前已加载的剧本，可在启动前恢复。也可改给 `snapshotJson` 字符串，直接测试坏 JSON、版本等失败输入。保留宿主变量、语言偏好及控制器设置，按需显式同步呈现。 |
| `invalidateSession` | 关闭会话，撤销旧输入权限。 |
| `releaseOutput` | 释放指定显示内容，之后切换语言时该显示不再交付。以 `token` 指定内容，缺省为当前 Main 令牌。 |
| `setupPresentation` | 单轨设置当前拍。多轨同步 Main 策略并处理已就绪的自动推进。直接调用剧情操作后，可再调用这步同步。 |
| `preparePresentation` | 仅多轨。同步策略并登记已就绪的推进，留到后续操作处理。 |
| `update` | `delta` 秒，默认 0。单轨更新呈现计时。多轨无 `token` 时先推进内置钟，再更新呈现及处理自动推进。多轨显式带 `token` 时仅更新该令牌的呈现策略。 |
| `notifyPrintingFinished`、`handleUserClick` | 交给推进控制器处理打印完成或点击。可带 `token`。省略时单轨取控制器绑定令牌，多轨取当前 Main 令牌。 |
| `requestAdvance` | 仅单轨，提出推进请求。可带 `token`，省略时取控制器令牌。 |
| `refreshPresentationLanguage` | 在语言操作后刷新控制器，`completePrinting` 缺省 true，允许主位置改变时完成打印。`secondaryOnly` 缺省 false。为 true 时单轨走副语言刷新，多轨仍按实际文字变化判断。 |
| `showDisplay`、`finishDisplayPrinting` | `showDisplay` 以当前有效文本载荷建立显示。`finishDisplayPrinting` 通知该显示打印完成。可带 `token`，缺省为当前 Main 令牌。 |
| `updateDisplay`、`clearDisplay` | 前者提交 `delta` 秒的显示寿命增量，默认 0。后者清除当前显示。两者独立于剧情和推进计时。 |

`throws` 是对失败类别的独立断言，录制时也检查。支持 `syntax`（加载剧本失败）、`argument`（参数值非法）、`controlFlow`（当前控制流不允许该操作）、`instructionBudget`（指令预算耗尽）、`execution`（其他运行错误，如入口或选项不存在、播放头超限）、`snapshot`（快照格式、版本或结构位置无效）。非法样例结构、未知操作、未命名的引用等属于样例错误。正常被丢弃的过期输入仍是成功操作。

## 每步的期望输出

每个 `expect` 都含 `error`、`result`、`turn`、`presentation`、`state` 五个键。

| 键 | 值 |
| --- | --- |
| `error` | 成功为 null。失败时含 `category`、`lineNumber`、`columnNumber`、`argument`、`snapshotPath`。源码行列从 1 起，运行错误缺显式位置时取当前节点行。不可用的值为 null。参数错误给参数名。快照 JSON 语法错误的行列相对快照输入。结构错误给 `snapshot…` 字段路径。 |
| `result` | lint 为 `{diagnostics, declarationDiagnostics}`。导出为 `{snapshot}`。恢复成功为 `{scriptChanged}`。其他为 null。 |
| `turn` | 剧情操作的批结果，异常时为已经产生的部分结果。没有批结果时为 null，有空批时仍给完整的七个空数组。 |
| `presentation` | 呈现操作的结果，异常时为已经产生的部分结果。没有结果时为 null，有空批时为 `{"deliveries":[]}`。 |
| `state` | 操作后的所有观察字段。若尚无可观察的执行状态则为 null。 |

lint 的两类诊断都含 `severity`（`error`、`warning`、`information`、`hint`）、`code`、`message`、`line`、`column`、`endLine`、`endColumn`。位置按输入的物理行列，保留分析器给出的范围及诊断顺序。内联标签声明对象转换为紧凑 ASCII JSON 后分析，键按 UTF-16 序数排序，数组保序。字符串短转义用 `\\`、`\b`、`\t`、`\n`、`\f`、`\r`，其余控制字符、非可打印 ASCII 及 `"`、`&`、`'`、`+`、`<`、`>`、反引号用四位大写十六进制 `\uXXXX` 转义（非 BMP 字符用两段）。引用的声明文件按文件文本分析，所以可测试声明 JSON 本身损坏的位置。

### 共用记录

下表列出每种记录的全部键。以 `null` 表示某个可空记录或字段缺失，以 `[]` 表示有该列表但无元素。

| 记录 | 字段与含义 |
| --- | --- |
| 令牌 | `sessionId`、`presentationId`。前者为会话占位符，空字符串表示会话失效，未绑定控制器的令牌可为 null 会话。后者在会话内标识拍点，0 表示没有可引用的拍。 |
| 标签 | `name`、`positionalArgs`、`namedArgs`。依源码及内建标签简写展开规则给出名称和原类型 JSON 参数。 |
| 本地化内容 | `primary` 和可空 `secondary`。每份含 `content`、`requestedLanguage`、`actualLanguage`、`segments`。语言字段可空。片段为 null 或有序 `{content,isLiteral}` 列表，整段正文是片段内容的拼接。 |
| AUTO 策略 | 可空。键为 `enabled`、`useEstimatedReadingTime`、`defaultWaitSeconds`。 |
| 文本／指令载荷 | `stepId`、`presentationId`、`stepType`（`text`、`directive`）、`lineNumber`、`text`、`speakerName`、`speakerId`、`tags`、`isNarration`、`autoPolicy`、`isAuto`。正文和可空名字各用本地化记录，名字和正文各自回退。 |
| 菜单 | `presentationId`、`lineNumber`、`containerName`、`isLoop`、`tags`、`selectableCount`、`options`。每项含 `id`（`option-<物理行号>`）、`lineNumber`、`text`（本地化标签）、`marker`（`*` 或 `+`）、`isConsumed`、`canSelect`、`tags`。 |
| 播放头呈现 | `laneId`、`laneName`、`isMain`、`token`、`status`、`payload`、`choice`、`autoPolicy`、`requiresInput`。Main 为 `root`，辅助 ID 为会话中按创建编号的 `track-N`。匿名辅助的 `laneName` 为空字符串。 |
| 执行诊断 | `kind`（`node`、`tag`、`choice`、`call`、`return`、`jump`、`end`、`warning`、`error`、`inputIgnored`）、`block`、`lineNumber`、`laneId`、`laneName`、`message`。 |
| 求值请求 | `requestId`、`sessionId`、`expression`、`lineNumber`、`columnNumber`。请求编号在会话内递增，表达式保留花括号内用于交付的源码。 |

执行状态为 `ready`、`suspendedAtBeat`、`awaitingChoice`、`waitingForClock`、`waitingForTrack`、`waitingForEvaluation`、`completed`、`error`。一般运行观察中的行号 0 代表暂无源码位置。

### 批结果 `turn`

| 数组 | 元素 |
| --- | --- |
| `outputs` | `kind`（`content`、`languageRefresh`、`trackEnded`、`sessionEnded`、`snapshotRestored`）、`sequence`（会话中的顺序号）、`sessionId`、`trackId`、`trackName`（匿名辅助为 null）、`isMain`、`token`、`payload`、`choice`、`languageChange`（`unchanged`、`secondaryOnly`、`primaryChanged`）。 |
| `tagDispatches` | 每次派发的标签数组，与 `laneTagDispatches` 一一对应。 |
| `laneTagDispatches` | `sessionId`、`laneId`、`laneName`、`isMain`、`lineNumber`、`tags`、`currentPayload`（派发当时的载荷）。 |
| `diagnostics` | 执行诊断。 |
| `clockResetRequests` | `sessionId`、`sourceName`、`clockId`、`lineNumber`。外部时钟清样本后请求宿主重新提供真实值。 |
| `deliveries` | `{kind,index}`。按执行先后记录交付。`output`、`laneTags`、`diagnostic`、`clockReset` 分别索引 `outputs`、`laneTagDispatches`、`diagnostics`、`clockResetRequests`，从 0 起。 |
| `evaluationRequests` | 本次产生的求值请求。当前仍待答复的问题另见 `state.evaluationRequests`。 |

### 呈现交付 `presentation`

对象仅含 `deliveries` 数组。每条交付含 `kind`、可空的 `token`、`turn`、`status`、`presentations` 和 `advanceCount`。推进、快显、隐藏、语言刷新分别用 `advanceRequested`、`fastForwardRequested`、`hideRequested`、`languageRefreshed`。拍或活动呈现改变用 `beatChanged`、`presentationsChanged`，附交付当时的执行状态和活动播放头呈现数组。`turnCompleted` 嵌套一整批剧情结果。`batchAdvanceLimitReached` 用 `advanceCount` 记录本批推进数。具体交付的 null 字段以样例为准。

### 执行状态 `state`

| 字段 | 值 |
| --- | --- |
| `status`、`token`、`requestedLanguage`、`defaultLanguage`、`secondaryLanguage` | 会话状态、当前 Main 令牌、整场请求主语言、文件默认语言及整场副语言。 |
| `block`、`lineNumber`、`node` | Main 当前节、源码行、节点种类（`none`、`text`、`directive`、`container`、`controlFlow`）。 |
| `payload`、`choice`、`autoPolicy` | Main 当前载荷、菜单及 AUTO 策略。 |
| `visitedItemIds` | 已消耗选项 ID，按 UTF-16 序数排序。 |
| `calls` | Main 调用栈，栈顶在先。每项含 `block`、`resumeLine`、`type`（`sectionCall`、`inlineBranch`）、`returnsToContainer`。 |
| `loops` | Main 活动循环，内层在先。每项含 `block`、`lineNumber`、`iteration`、`limit`。 |
| `active`、`retained` | 活动输入呈现及保留显示，各项为播放头呈现记录。保留列表可能含已结束辅助头的最后输出。 |
| `elapsedSeconds`、`clocks` | 本会话显式传入的累计秒数和按 ID 升序的时钟列表。每钟含 `clockId`、`name`、`sourceName`、`ownerLaneId`、`isExternal`、`position`、`declaredAtElapsedSeconds`、`lineNumber`。外部钟缺样本时 `position` 为 null。 |
| `clockGates` | 待决门控，按播放头调度顺序。每条含 `laneId`、`laneName`、`token`、`clockName`、`clockId`、`sourceName`、`clockPosition`（当前值或 null）、`position`（阈值）、`lineNumber`。 |
| `evaluationRequests` | 当前待答复的求值请求。 |
| `presentation` | Main 推进控制器的状态，未建立时为 null。 |
| `multiHasDeferredAdvance` | 多轨控制器是否有待下批处理的推进，非多轨模式为 null。 |

`state.presentation` 含 `token`、`phase`（`idle`、`printing`、`holding`、`completed`）、`elapsedInPhase`、`queuedAdvance`、`canFastForward`、`canHandleUserClick`、`allowClickInterruptHold`、`fastForwardLockDuration`、`fastForwardLockRemaining`、`holdDuration`、`minimumHoldDuration`、`minimumHoldRemaining`、`autoAdvanceDuration`、`autoAdvanceRemaining`、`autoAdvanceOnHoldEnd`、`usesEstimatedWait`、`usesEstimatedAuto`、`autoAdvanceSource`（`None`、`.next`、`#AUTO`、`#`）及 `hasDeferredAdvance`。时长单位为秒。无限快显锁用字符串 `"Infinity"`。

### 规范化快照

执行器以该实现导出的原始数据执行后续恢复，只将导出结果投影为下列规范化结构。比较的是保存的语义状态及恢复的效果，重放无需交换不同实现的原始快照字节。版本 1 的 `snapshot` 包含下列字段。

| 字段 | 值 |
| --- | --- |
| `version`、`scriptFingerprint` | 快照格式版本和剧本指纹占位符。 |
| `presentationCounter`、`trackCounter`、`clockCounter`、`outputSequence`、`elapsedSeconds` | 导出时的计数和逻辑时间。 |
| `lanes` | Main 在首、其余播放头按调度登记顺序。每项含 `id`、`name`、`status`、`cursor`、`step`、当前呈现编号 `presentation`、`auto`、`payload`、`choice`、`calls`、`loops`、`defaultClock`、`pendingClock`、`pendingClockStep`、`pendingTrack`、`pendingTrackStep`、`nextTag`。时钟／辅助引用是 ID，`nextTag` 是继续派发的索引。快照中的栈从底到顶。 |
| `namedTracks` | 按登记顺序的 `{name,lane}`，lane 是活动辅助 ID 或表示终态的 null。 |
| `clocks` | 按 ID 升序，每项为 `{id,name,source,owner,position,declaredAt,declaration,tag}`。position 为实例自身数值，外部样本另存。declaration 为位置引用，tag 为该拍修饰符的零基索引。 |
| `sourcePositions` | `{source,position}` 数组，按来源名 UTF-16 序数排序。 |
| `visited`、`otherVisitedIds` | 按剧本遍历顺序的已消耗选项位置引用，及排序后的额外选项 ID。 |
| `releasedMain` | 已释放的 Main 呈现编号，无则为 0。 |
| `retained` | `{lane,name,step,payload}` 数组，保留发布内容的来源及身份。 |

快照的脚本位置引用是 `{section,path,kind}`。根节名为 `root`，步列表从空路径起算。步和选项按零基下标追加 `/N`，选项内的拍列表再追加 `/steps`。种类为 `stepList`、`text`、`directive`、`container`、`option:*`、`option:+` 或 `flow:jump`、`flow:call`、`flow:return`、`flow:break`、`flow:end`。游标 `{steps,index,previous,next}` 含列表引用、下一步的零基索引及相邻节点种类，两端的缺失种类为 null。

快照中的 `auto` 为 `{enabled,estimated,seconds,scope}`，scope 为节名或 null。保存的 `payload` 为 `{presentation,stepId,auto}`，加载时按剧本和宿主当前语言重建内容。保存的 `choice` 是 `{item,consumed,selectable}` 数组，item 为位置引用，每项保留导出时的消费和可选性。`calls` 栈帧为 `{cursor,type,loopDepth,container,returnToContainer,auto}`。`loops` 项为 `{target,iteration,limit,resume,callDepth}`，resume 也是栈帧。未保存的引用或记录为 null。

## 比较与录制

**比较规范化后的 JSON 结构。** 对象按键集合比较，数组逐项保序。字符串按解码后的字符精确比较，保留空格、大小写及换行。null、字段缺失和空数组各自独立。数值使用 JSON 十进制字面值的精确数值比较，例如 `1`、`1.0`、`1e0` 相等。计数和编号用有符号 64 位整数，时间和采样值用 IEEE 754 binary64。录制以十进制整数或能往返读回同一 binary64 值的最短十进制表示写出，零统一为 0。指数的拼写、JSON 转义和排版无须逐字节一致。快照的累计时间和时钟位置由操作输入决定，按实际数值比较。

每个样例独立维护会话、动态文本步 ID、指纹三张映射。按操作先后处理结果，每步遍历 JSON 对象时按 UTF-16 序数键顺序、遍历数组时按下标顺序。在各自映射中首次遇到非空标识，就分配 `$session1`、`$step1`、`$fingerprint1` 等，之后相同标识复用同一占位符。对应字段为 `sessionId`、`stepId`、`scriptFingerprint`。`inputIgnored` 消息中的会话部分同样映射，保留拍号和文本。有序编号、脚本自身的字面量及标签参数不替换。无穷量以 `"Infinity"`、`"-Infinity"` 表示，未定义的非有限观测用 `"NaN"`。输入样本使用有限数或明确允许的 null。

诊断保留公开文本、类别和位置。数字按固定不变格式，参数校验的运行诊断文本规范成 `argument:<样例参数名>`。节点进入诊断用前文的节点种类名，指令或容器的名称型消息仍保留 `#名称`。快照引用、游标相邻类型及状态已使用上文的语义名称。错误位置使用样例字段名，例如 `delta`、`source`、`primaryLanguage`。录制输出用 UTF-8、LF、两空格缩进。对象键按 UTF-16 序数排序，文件的 `version` 和步骤的 `op` 提前，步骤的 `expect` 放在参数后。

先在仓库根安装 Reader 高亮依赖，然后执行测试。样例由 Core 测试项目自动发现，Reader 发布也运行该项目。

```sh
pnpm --dir src/Ktory.VSCode install --frozen-lockfile
dotnet test tests/Ktory.Core.Tests
node --test tests/Ktory.Reader.Tests/*.test.cjs
```

Rust 可用 `cargo test --workspace` 重放样例，或用 `cargo run -p ktory-conformance --release --bin conformance` 查看逐例报告。pass 表示全部步骤一致，fail 表示回放失败，pending 在首个时钟、呈现、显示或快照操作、启用 `config.presentation` 后的首个运行态步骤，或运行时返回 `Unsupported` 时停止，并列出原因。所有目录均不得有 fail。`diagnostics/`、`tags/`、`flow/`、`text/`、`conditions/`、`languages/`、`session/` 和 `bundled/` 必须 pass，允许因上述操作或 `config.presentation` 而 pending。

新增样例时先写操作及必要的 `throws`，可省略 `expect`。设置 `KTORY_RECORD_CONFORMANCE` 为 `1` 录制全部，或设为相对 `cases/` 的单个路径只录制该样例，其余样例照常比较。录制完成后审阅 diff，确认行为符合规格，再取消变量并正常重放。录制只在样例所有步骤成功执行后替换该文件。

```sh
KTORY_RECORD_CONFORMANCE=flow/choice-once-and-persistent.json dotnet test tests/Ktory.Core.Tests --filter 'FullyQualifiedName~ConformanceTests.Replay'
```

```powershell
$env:KTORY_RECORD_CONFORMANCE = '1'
dotnet test tests/Ktory.Core.Tests --filter 'FullyQualifiedName~ConformanceTests.Replay'
Remove-Item Env:KTORY_RECORD_CONFORMANCE
```

## 覆盖索引

`samples/sample.ktr`（《磷光》）是当前 `samples/*.ktr` 的唯一剧本。固定路径从根节 lint 后开始，逐拍推进 64 个文本拍和 2 个指令拍并进入完成状态。该剧本没有选择、跳转或条件分支。灯塔测试剧本另用固定的答复和选项序列走过全部五个选项，包含前后两种钥匙状态。

现有 Core 测试文件列在下表。HTTP、WASM、反射检查等由原单元测试继续执行。表中对应样例记录这些接口使用的可移植行为。

| 原测试文件与主题 | 代表样例 |
| --- | --- |
| BuiltinTagsTests.cs · 内建参数、AUTO 与宿主标签 | [内建参数](cases/diagnostics/wait-unknown-argument.json)、[宿主 .auto 与 AUTO](cases/text/host-auto-vs-auto-region.json) |
| BundledSampleTests.cs · 随附剧本、标签声明 | [磷光](cases/bundled/phosphorescence.json) |
| ClockDeclarationParserTests.cs · 声明和引用校验 | [重名时钟](cases/diagnostics/clock-duplicate-name.json)、[先使用后声明](cases/diagnostics/clock-reference-before-declaration.json) |
| ClockDeclarationRuntimeTests.cs · 初始化、重置、派发顺序 | [延迟声明](cases/clock/built-in-starts-at-zero-and-gates-tags.json)、[重置交付顺序](cases/clock/reset-orders-tag-and-reset-deliveries.json) |
| ClockExecutionTests.cs · 门控、撤回样本、原子更新 | [撤回外部样本](cases/clock/pushed-position-and-null-clear.json)、[原子批次](cases/clock/invalid-batch-is-atomic.json) |
| ConditionPolicyTests.cs · 三种条件模式、暂停答复 | [严格模式](cases/conditions/strict-warns-only-for-unknown.json)、[预览模式](cases/conditions/preview-enables-only-unknown.json)、[暂停及拒绝坏答复](cases/conditions/partial-stale-or-extra-answers.json) |
| CoreConformanceTests.cs · 文本、节、过程、不可选项 | [富文本和注音](cases/text/markdown-and-ruby.json)、[旁白与冒号](cases/text/narration-and-first-colon.json)、[调用栈](cases/flow/nested-calls-and-explicit-return.json)、[越过菜单](cases/flow/no-selectable-options.json) |
| DecoratorBoundaryTests.cs · 修饰符作用域 | [越节悬空](cases/diagnostics/dangling-decorator-after-section.json)、[分支归属](cases/text/branch-decorator-ownership.json) |
| DisplayLifetimeTests.cs · 显示寿命及旧通知 | [显示寿命](cases/presentation/duration-after-printing.json)、[替换显示](cases/presentation/replacing-display-rejects-old-finish.json) |
| EdgeCasesTests.cs · 零次、重入及跳出循环 | [零值循环](cases/flow/loop-zero.json)、[重入派发](cases/flow/text-loop-count.json)、[宿主 break](cases/flow/host-break-text-loop.json) |
| ExecutionDiagnosticsTests.cs · 跟踪、计时及执行错误 | [空调用栈返回](cases/flow/return-empty-stack.json)、[估时观测](cases/presentation/estimated-wait-and-secondary-refresh.json) |
| HttpSessionRegressionTests.cs · 加载及入口失败 | [关闭后加载失败](cases/session/parse-failure-after-explicit-close.json)、[坏入口](cases/session/failed-entry-expires-previous-input.json) |
| KtoryLinterTests.cs · 句法错误和静态警告 | [缺少跳转目标](cases/diagnostics/missing-jump-target.json)、[未引用节](cases/diagnostics/lint-unused-section.json)、[不可达](cases/diagnostics/lint-unreachable.json) |
| LanguageOutputTests.cs · 主副语言独立、刷新和保留内容 | [名字独立回退](cases/languages/independent-name-and-text.json)、[相同字符的两个译文](cases/languages/secondary-identical-characters.json)、[已结束辅助刷新](cases/languages/secondary-after-track-end.json) |
| LighthouseSceneTests.cs · 灯塔调查 | [完整调查](cases/flow/lighthouse-investigation.json) |
| LocalizationFallbackTests.cs · 缺译、字面说话人 | [第三语言](cases/languages/third-language-fallback.json)、[未本地化文本](cases/languages/secondary-unlocalized.json) |
| MultiTrackBridgeTests.cs · 多轨输出顺序、Main 输入 | [同批的末句和终止](cases/tracks/one-batch-keeps-final-output.json)、[辅助令牌](cases/tracks/auxiliary-token-does-not-own-main-input.json) |
| MultilangSpeakerAndOptionTests.cs · 说话人身份和菜单译文 | [别名大小写](cases/text/speaker-case-sensitive.json)、[双语菜单](cases/languages/menu-refresh-keeps-guard-and-consumption.json) |
| ParserSpeakerValidationTests.cs · 空声明及有效别名 | [空声明](cases/diagnostics/empty-speaker-declaration.json)、[空名字](cases/diagnostics/empty-speaker-name.json)、[别名和默认修饰符](cases/text/speaker-default-groups.json) |
| PlayheadExecutionTests.cs · 命名／匿名辅助、await、stopTrack | [匿名等待初始化](cases/tracks/anonymous-await-initializes-clock.json)、[具名重入](cases/tracks/named-reentry-creates-once.json)、[停止前后](cases/tracks/stop-before-create-and-after-create.json) |
| PresentationResultTests.cs · 有序结果、推进模式 | [宿主推进](cases/presentation/host-owned-advance.json)、[先过钟再推进](cases/presentation/multi-tick-orders-clock-then-advances.json) |
| PresentationTimingTests.cs · wait、next、快显锁和 AUTO | [并行计时](cases/presentation/next-and-wait-run-concurrently.json)、[快显锁](cases/presentation/finite-skippable-lock.json)、[AUTO 区域退出](cases/presentation/automatic-region-expiration.json) |
| PreviewBridgeTests.cs · 加载失败后重开 | [关闭后加载失败](cases/session/parse-failure-after-explicit-close.json) |
| RawTextTests.cs · 围栏及片段边界 | [多行纯文本](cases/text/multiline-raw.json)、[未闭合位置](cases/diagnostics/raw-inline-unclosed.json)、[双语片段](cases/languages/raw-segments-through-fallback.json) |
| ReaderBridgeContractTests.cs · 过期令牌、预览及名字 | [替换菜单](cases/session/replacement-expired-menu.json)、[显式预览](cases/conditions/preview-enables-only-unknown.json)、[独立名字](cases/languages/independent-name-and-text.json) |
| ReaderClockBridgeTests.cs · music.position 与不可用样本 | [真实来源名和 null](cases/clock/pushed-position-and-null-clear.json)、[过期来源](cases/clock/old-session-samples-ignored.json) |
| RuntimeBoundaryRegressionTests.cs · 根节入口及未知容器 | [显式入口](cases/flow/root-vs-explicit-entry.json)、[未知容器](cases/flow/unknown-container.json)、[容器守卫为假](cases/flow/unknown-container-guard-false.json) |
| SecondaryLanguageBridgeTests.cs · 刷新保留现拍和效果 | [独立主／副输出](cases/languages/independent-name-and-text.json)、[会话范围](cases/languages/session-scoped-refresh.json) |
| SectionBoundaryTests.cs · 节边界与根节恢复 | [退缩进](cases/flow/section-boundary.json)、[自然结束回根节](cases/flow/section-jump-natural-end-resumes-root.json) |
| SectionLanguageTests.cs · 段落覆写及关闭副位置 | [段落语言和宿主覆写](cases/languages/section-primary-and-runtime-overrides.json)、[固定副语言 off](cases/languages/section-secondary-off.json) |
| SessionApiTests.cs · 核心与宿主间的操作和结果 | [标签按批交付](cases/text/host-args-typed.json)、[条件按请求答复](cases/conditions/host-yes-releases-node-not-tags-twice.json)、[呈现交付](cases/presentation/multi-tick-orders-clock-then-advances.json) |
| SessionInputRegressionTests.cs · 重复、重开及过期输入 | [重开后同拍号](cases/session/restart-reuses-numeric-id-not-token.json)、[旧呈现回调](cases/session/restart-expired-presentation-callback.json)、[旧数值拍号](cases/session/numeric-stale-choice.json) |
| SessionSnapshotTests.cs · 恢复、剧本修改和失败原子性 | [原剧本往返](cases/snapshot/beat-roundtrip.json)、[等待和标签游标](cases/snapshot/waiting-for-track-with-pending-tags.json)、[文本修订](cases/snapshot/edited-script-remaps-position.json)、[结构不兼容](cases/snapshot/incompatible-script-keeps-active-session.json) |
| SpeakerDefaultTests.cs · 默认组覆盖及前向引用 | [本句整组覆盖](cases/text/speaker-default-groups.json)、[跨节和选项正文](cases/text/speaker-default-forward-lookup.json) |
| SpecificationUseCasesTests.cs · 缺译、首拍、快显和调查循环 | [主语言回退](cases/languages/primary-default-fallback.json)、[选项首拍及消费](cases/flow/choice-once-and-persistent.json)、[快显和 next](cases/presentation/next-starts-after-printing.json)、[宿主跳出调查](cases/flow/host-break-choice-loop.json) |
| TagDeclarationTests.cs · 标签声明、参数类型和范围 | [错误声明](cases/tags/invalid-declaration-schema.json)、[参数类型](cases/tags/typed-boolean.json)、[围栏后的诊断区间](cases/tags/ranges-after-literal.json) |
| TrackParserTests.cs · await 位置、参数和旧语法迁移 | [await 相邻限制](cases/diagnostics/await-separated-from-track-by-tag.json)、[未知参数](cases/diagnostics/track-with-unknown-argument.json)、[旧并行语法](cases/diagnostics/removed-parallel.json) |
| ConformanceTests.cs · 样例发现、录制及随附剧本门禁 | [磷光](cases/bundled/phosphorescence.json) |

重复的打印完成通知按规格 §5.2.2 记录 `inputIgnored`，单轨和多轨一致，且都维持原计时。参见[单轨样例](cases/presentation/duplicate-printing-finish-keeps-hold.json)和[多轨样例](cases/presentation/multi-duplicate-printing-finish-keeps-hold.json)。
