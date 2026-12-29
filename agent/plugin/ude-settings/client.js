window.__ModuleLoader__.load({
  id: '@local/ude-settings',
  factory(require) {
    const React = require('react')
    const h = React.createElement

    const NS = 'ude-settings'
    const zh = {
      nav: 'UDE',
      title: 'UDE 设计引擎',
      intro: '这里是配置默认值，保存后重启 DSH 生效。不会实时操作当前项目。',
      general: '通用',
      workspace: 'UDE workspace',
      output: '输出目录',
      cache: '缓存目录',
      ffmpeg: 'FFmpeg 路径',
      vulkan: 'Vulkan DLL',
      design: '设计模式',
      designHint: '三种模式共用同一套架构；自由模式也必须先写架构说明。',
      performance: '性能',
      recording: '录制',
      assets: '素材',
      ai: 'AI 生成',
      tests: '测试',
      save: '保存',
      restart: '保存后需要重启 DSH 才会生效。',
      saved: '已保存。请重启 DSH 使配置生效。',
      failed: '保存失败，请查看控制台。',
      unavailable: 'UDE 配置命名空间尚未就绪，请重启 DSH 后重试。',
      runTests: '运行配置检查',
      checksOk: '配置检查通过。',
      checksFailed: '配置检查发现问题。',
      dirty: '有未保存修改',
      clean: '没有未保存修改',
      designMode: '默认设计模式',
      planLock: '默认锁写',
      blockStrategy: 'Block 设计策略',
      blockWorkers: '常驻 Block Designer 数量',
      blockMaxDepth: '最大嵌套层级',
      blockMaxWidth: '每层最大块数',
      strategySingle: 'A · 2号单会话（默认，小任务）',
      strategyNote: '小任务用 A；大任务切 B，B 的 worker 会常驻加载设计 skill，逐块清任务上下文。',
      strategyPool: 'B · 常驻 Block 池（大任务）',
      strategySplit: 'C · 拆分模式（Designer → Executor）',
      supervisionMode: '监督模式',
      'help.supervisionMode': '控制自动化推进还是在 Lead / 终稿阶段暂停确认。',
      'sup.auto': '自动推进',
      'sup.confirmLead': 'Lead 方案后确认',
      'sup.confirmFinal': '终稿导出前确认',
      maxLayersPerBlock: '单块最大图层数',
      'help.maxLayersPerBlock': '单个隔离 Block 允许创建的最大图层数上限（10–200，默认 65）。',
      controlPlane: 'Control Plane 同步',
      controlPlaneUrl: 'Control Plane 地址',
      'help.controlPlaneUrl': 'ude serve 暴露的 Control Plane 地址（默认 http://127.0.0.1:43120）。',
      cpSyncHint: '在本地 Profile 与 ude serve Control Plane 之间双向同步配置。',
      cpCheck: '检查状态',
      cpPull: '从 Control Plane 拉取',
      cpPush: '推送到 Control Plane',
      cpOpenStudio: '打开 UDE Studio',
      cpStart: '拉起引擎',
      cpStop: '停止引擎',
      cpStarting: '正在拉起引擎…',
      cpStopping: '正在停止引擎…',
      cpStarted: '引擎已拉起并同步共享配置。',
      cpStopped: '引擎已停止。',
      cpOnline: '运行中',
      cpOffline: '待命 · 0 引擎占用',
      cpChecking: '正在检查…',
      cpPulled: '已拉取配置到当前草稿，请点击保存生效。',
      cpPushed: '已推送当前草稿到 Control Plane。',
      cpFailed: 'Control Plane 操作失败。',
      roleRoutes: '角色 → Harness 路由与模型',
      roleRoutesHint: '为各个设计角色指定默认执行的 Harness 路由名称（默认 dsh）与可选模型覆盖。',
      concurrency: '跨 Harness 并发调度',
      maxParallelWorkers: '最大并发 Worker 数',
      'help.maxParallelWorkers': '内置调度池同时运行的跨 Harness worker 上限（1–12，默认 3）。',
      autoSpawnOnDispatch: '分派时自动拉起 Worker',
      'help.autoSpawnOnDispatch': '开启后，调用 agent_dispatch / agent_dispatch_batch 时自动在后台拉起目标 worker。',
      routeLead: 'Design Lead 路由',
      routeSpecialist: 'Specialist 路由',
      routeBlockDesigner: 'Block Designer 路由',
      routeBlockExecutor: 'Block Executor 路由',
      routeReviewer: 'Visual Reviewer 路由',
      routePm: 'PM 路由',
      modelLead: 'Design Lead 模型覆盖',
      modelSpecialist: 'Specialist 模型覆盖',
      modelBlockDesigner: 'Block Designer 模型覆盖',
      modelBlockExecutor: 'Block Executor 模型覆盖',
      modelReviewer: 'Visual Reviewer 模型覆盖',
      'help.route': '该角色默认分派的 Harness / 执行器标识，例如 dsh。',
      'help.model': '可选的模型名称覆盖；留空时使用目标 Harness 默认模型。',
      cpu: 'CPU 核心数',
      gpu: 'GPU 选择',
      gpuMemory: 'GPU 内存预算 (MB)',
      rtMode: '光线追踪',
      rtIntensity: 'RT 混合强度',
      spp: '单像素光线数',
      canvas: 'Canvas 预设',
      recSource: '默认录制源',
      refreshSources: '刷新源',
      scanning: '正在扫描窗口/桌面/音频…',
      sourceFailed: '源目录桥不可用；请确认 DSH 已重启。',
      recAudio: '默认音频源',
      recCodec: '编码',
      recBitrate: '码率 (kbps)',
      recOutput: '保存目录',
      aiAllowed: '允许 AI 启动录制',
      assetRoots: '额外素材根目录（每行一个）',
      imageProvider: '生图 provider',
      videoProvider: '生视频 provider',
      'help.workspace': 'UDE 工作区根目录。留空时使用 UDE_WORKSPACE 环境变量。',
      'help.output': '渲染、导出和录制的输出根目录。相对路径按工作区解析。',
      'help.cache': '临时缓存目录，可安全清理。',
      'help.ffmpeg': 'FFmpeg 可执行文件。留空时自动查找 tools/bin 或 PATH。',
      'help.vulkan': '可选的 Vulkan 3D 后端 DLL。留空时使用内置 wgpu。',
      'help.designMode': 'DSH 简单模式 = 默认零驻留，按需通过 ude-pm 拉起引擎；UDE 专业模式 = UDE Studio 集中启动与多角色编排；自由模式 = 单个模型会话按需装配工具和 skill。锁写决定是否使用统一文档/批处理协议。',
      'help.planLock': '开启时使用统一设计文档/批处理入口，manifest 接受后才能写入；关闭时模型逐个直接调用工具，按需使用端口，不再强制 manifest 交接。',
      'help.blockStrategy': 'A 由 2号在单会话里顺序隔离区块，skill 缓存最省；B 用常驻 Block Designer 池逐块设计，适合大任务和严格隔离。默认 A，关键任务可切 B。',
      'help.blockWorkers': 'B 模式下同时保留的常驻设计 worker 数；块多时排队，不并发开太多。',
      'help.blockDepth': '设计树最大嵌套深度；越深越细，但返修和上下文成本越高。',
      'help.blockWidth': '每一层最多拆多少个设计块；超过时排队或合并。',
      'help.cpu': '引擎用于 CPU 规划/效果的 worker 数。保存后下次启动生效。',
      'help.gpu': '自动选择，或强制独显/集显。不可用时任务应报错而不是静默换后端。',
      'help.gpuMemory': '纹理内存预算，单位 MB；默认 4096。设计机可调高换性能，内存紧张时调低。',
      'help.rtMode': '关闭光追、用引擎光追、或用 Vulkan 光追。',
      'help.rtIntensity': '光追结果与光栅结果的混合比例，0 为全光栅，1 为全光追。不是灯光强度。',
      'help.spp': '每像素光线采样数。越高越干净，成本越高。',
      'help.canvas': '新建项目的画布尺寸预设；不是录制分辨率。',
      'help.recSource': '从当前桌面和打开窗口中选择；录制源是精确的窗口标题或 desktop。',
      'help.recAudio': '选择实际音频设备，或 none。系统 loopback 仍需后端支持。',
      'help.recCodec': '录制编码。h264 兼容性最好，prores 文件更大。',
      'help.recBitrate': '视频码率，单位 kbps；越高画质越好、文件越大。',
      'help.recOutput': '录制文件保存目录；相对路径按工作区解析。',
      'help.aiAllowed': '允许 AI 通过 MCP 启动录制。默认关闭；录制仍应可见。',
      'help.assetRoots': '额外素材根目录，每行一个；用于索引，不复制大文件。',
      'help.provider': '生图/生视频 provider id 或本地 CLI 名称；凭证由 DSH 管理。',
      'mode.simple': 'DSH 简单模式',
      'mode.pro': 'UDE 专业模式',
      'mode.free': '自由模式',
      'mode.on': '开启',
      'mode.off': '关闭',
      'mode.auto': '自动',
      'mode.discrete': '独立显卡',
      'mode.integrated': '集成显卡',
      'mode.rt.off': '关闭',
      'mode.rt.engine': '引擎光追',
      'mode.rt.vulkan': 'Vulkan 光追',
      'mode.desktop': '整个桌面',
      'mode.audioNone': '无音频',
      'hint.blend': '0 = 全光栅，1 = 全光追',
      recControl: '录制控制',
      startRec: '开始录制',
      stopRec: '停止录制',
      recIdle: '未录制',
      recActive: '录制中',
      recError: '录制服务不可用：请先在 General → UDE workspace 填写包含 tools/bin/ude.exe 的工作区，保存并重启 DSH。',
      recHelp: '使用上方源/音频/编码设置开始录制；录制中有红点和计时。',
      fonts: '字体',
      fontConfig: '主动配置字体',
      fontHelp: '扫描本机字体，生成可读的中英文标注页；AI 字体校验由独立子代理完成。',
      fontBuild: '生成字体标注页',
      fontBuilding: '正在生成…',
      fontReviewing: '正在标注字体页…',
      fontIdle: '尚未生成',
      fontReady: '已生成',
      fontFailed: '生成失败',
      fontUnstable: '自动标注未完成，当前网络可能不稳定；字体表暂时不可用。',
      fontRetry: '重试',
      freeNote: '锁写关闭 = 直接调用工具；锁写开启 = 统一格式 + 批处理 + manifest 交接。',
    }
    const en = {
      nav: 'UDE',
      title: 'UDE design engine',
      intro: 'Profile-level defaults. Restart DSH after saving. This page does not operate a live project.',
      general: 'General',
      workspace: 'UDE workspace',
      output: 'Output folder',
      cache: 'Cache folder',
      ffmpeg: 'FFmpeg path',
      vulkan: 'Vulkan DLL',
      design: 'Design',
      designHint: 'All modes share the same architecture; free mode also starts with an architecture note.',
      performance: 'Performance',
      recording: 'Recording',
      assets: 'Assets',
      ai: 'AI generation',
      tests: 'Checks',
      save: 'Save',
      restart: 'Restart DSH after saving for the defaults to take effect.',
      saved: 'Saved. Restart DSH to apply.',
      failed: 'Save failed; see the console.',
      unavailable: 'UDE settings namespace is not ready. Restart DSH and reopen Settings.',
      runTests: 'Run configuration checks',
      checksOk: 'Configuration checks passed.',
      checksFailed: 'Configuration checks found problems.',
      dirty: 'Unsaved changes',
      clean: 'No unsaved changes',
      designMode: 'Default design mode',
      planLock: 'Default write lock',
      blockStrategy: 'Block design strategy',
      blockWorkers: 'Persistent block designers',
      blockMaxDepth: 'Maximum nesting depth',
      blockMaxWidth: 'Maximum blocks per level',
      strategySingle: 'A · Lead single session (default, small tasks)',
      strategyPool: 'B · Persistent block pool (large tasks)',
      strategySplit: 'C · Split pipeline (Designer → Executor)',
      strategyNote: 'Use A for small tasks; B keeps design workers warm and clears task context between blocks.',
      supervisionMode: 'Supervision mode',
      'help.supervisionMode': 'Choose full automation or pause for confirmation at Lead plan or final export.',
      'sup.auto': 'Automatic',
      'sup.confirmLead': 'Confirm after Lead plan',
      'sup.confirmFinal': 'Confirm before final export',
      maxLayersPerBlock: 'Max layers per block',
      'help.maxLayersPerBlock': 'Maximum layers allowed inside a single isolated block (10–200, default 65).',
      controlPlane: 'Control Plane sync',
      controlPlaneUrl: 'Control Plane URL',
      'help.controlPlaneUrl': 'Base URL of the ude serve Control Plane (default http://127.0.0.1:43120).',
      cpSyncHint: 'Bidirectionally sync settings between this profile and the ude serve Control Plane.',
      cpCheck: 'Check status',
      cpPull: 'Pull from Control Plane',
      cpPush: 'Push to Control Plane',
      cpOpenStudio: 'Open UDE Studio',
      cpStart: 'Start Engine',
      cpStop: 'Stop Engine',
      cpStarting: 'Starting engine…',
      cpStopping: 'Stopping engine…',
      cpStarted: 'Engine started and settings synced.',
      cpStopped: 'Engine stopped.',
      cpOnline: 'Online',
      cpOffline: 'Standby · 0 idle',
      cpChecking: 'Checking…',
      cpPulled: 'Pulled into draft. Click Save to persist.',
      cpPushed: 'Pushed current draft to Control Plane.',
      cpFailed: 'Control Plane request failed.',
      roleRoutes: 'Role → Harness routing & models',
      roleRoutesHint: 'Target Harness route (default: dsh) and optional model override for each design role.',
      concurrency: 'Cross-harness concurrency',
      maxParallelWorkers: 'Max parallel workers',
      'help.maxParallelWorkers': 'Upper bound on concurrent cross-harness workers in the built-in dispatcher pool (1–12, default 3).',
      autoSpawnOnDispatch: 'Auto-spawn on dispatch',
      'help.autoSpawnOnDispatch': 'When enabled, agent_dispatch / agent_dispatch_batch automatically spawns target workers.',
      routeLead: 'Design Lead route',
      routeSpecialist: 'Specialist route',
      routeBlockDesigner: 'Block Designer route',
      routeBlockExecutor: 'Block Executor route',
      routeReviewer: 'Visual Reviewer route',
      routePm: 'PM route',
      modelLead: 'Design Lead model override',
      modelSpecialist: 'Specialist model override',
      modelBlockDesigner: 'Block Designer model override',
      modelBlockExecutor: 'Block Executor model override',
      modelReviewer: 'Visual Reviewer model override',
      'help.route': 'Harness or runner identifier assigned to this role, e.g. dsh.',
      'help.model': 'Optional model override; leave blank to use the target Harness default.',
      cpu: 'CPU cores',
      gpu: 'GPU selection',
      gpuMemory: 'GPU memory budget (MB)',
      rtMode: 'Ray tracing',
      rtIntensity: 'RT blend intensity',
      spp: 'Samples per pixel',
      canvas: 'Canvas preset',
      recSource: 'Default recording source',
      refreshSources: 'Refresh sources',
      scanning: 'Scanning windows, desktop and audio…',
      sourceFailed: 'Source bridge unavailable; restart DSH and retry.',
      recAudio: 'Default audio source',
      recCodec: 'Codec',
      recBitrate: 'Bitrate (kbps)',
      recOutput: 'Output folder',
      aiAllowed: 'Allow AI to start recording',
      assetRoots: 'Extra asset roots (one per line)',
      imageProvider: 'Image provider',
      videoProvider: 'Video provider',
      'help.workspace': 'UDE workspace root. Blank uses the UDE_WORKSPACE environment variable.',
      'help.output': 'Root for renders, exports and recordings; relative paths resolve against the workspace.',
      'help.cache': 'Temporary cache directory; safe to clear.',
      'help.ffmpeg': 'FFmpeg executable. Blank searches tools/bin and PATH.',
      'help.vulkan': 'Optional Vulkan 3D backend DLL. Blank uses the built-in wgpu backend.',
      'help.designMode': 'Simple is DSH zero-idle mode with lazy ude-pm boot; Pro runs centralized UDE Studio orchestration; Free is one model session assembling tools and skills on demand. planLock decides whether the unified document/batch protocol is used.',
      'help.planLock': 'On uses the unified design document and batch entry; writes wait for manifest acceptance. Off bypasses the manifest handoff and calls tools directly, using ports on demand.',
      'help.blockStrategy': 'A lets the design lead isolate blocks in one session for the best skill-cache reuse; B uses a persistent block-designer pool for large tasks and strict isolation. Default A; switch to B for critical work.',
      'help.blockWorkers': 'How many persistent design workers B keeps; extra blocks queue instead of opening many agents.',
      'help.blockDepth': 'Maximum design-tree depth; deeper is more detailed but costs more revisions and context.',
      'help.blockWidth': 'Maximum blocks per level; excess blocks queue or merge.',
      'help.cpu': 'Worker count for CPU planning/effects. Applied on the next start.',
      'help.gpu': 'Automatic, discrete or integrated GPU. An unavailable choice should fail visibly, never silently switch.',
      'help.gpuMemory': 'Texture memory budget in MB; default 4096. Raise for speed on a design workstation, lower under memory pressure.',
      'help.rtMode': 'Ray tracing off, engine ray tracing, or Vulkan ray tracing.',
      'help.rtIntensity': 'Blend ratio between ray-traced and raster results: 0 raster, 1 full ray tracing. Not light strength.',
      'help.spp': 'Samples per pixel. Higher is cleaner and slower.',
      'help.canvas': 'Canvas size preset for new projects; not a recording resolution.',
      'help.recSource': 'Choose the desktop or an open window; the stored source is desktop or an exact window title.',
      'help.recAudio': 'Choose a real audio device or none. System loopback still depends on the backend.',
      'help.recCodec': 'Recording codec. h264 is the most compatible; ProRes creates larger files.',
      'help.recBitrate': 'Video bitrate in kbps. Higher means better quality and larger files.',
      'help.recOutput': 'Recording folder; relative paths resolve against the workspace.',
      'help.aiAllowed': 'Allow AI to start recording through MCP. Off by default; recording should still be visible.',
      'help.assetRoots': 'Extra asset roots, one per line; indexed rather than copied.',
      'help.provider': 'Image/video provider id or local CLI name; credentials are managed by DSH.',
      'mode.simple': 'DSH Simple Mode',
      'mode.pro': 'UDE Pro Mode',
      'mode.free': 'Free Mode',
      'mode.on': 'On',
      'mode.off': 'Off',
      'mode.auto': 'Auto',
      'mode.discrete': 'Discrete GPU',
      'mode.integrated': 'Integrated GPU',
      'mode.rt.off': 'Off',
      'mode.rt.engine': 'Engine ray tracing',
      'mode.rt.vulkan': 'Vulkan ray tracing',
      'mode.desktop': 'Entire desktop',
      'mode.audioNone': 'No audio',
      'hint.blend': '0 = raster, 1 = full ray tracing',
      recControl: 'Recording control',
      startRec: 'Start recording',
      stopRec: 'Stop recording',
      recIdle: 'Not recording',
      recActive: 'Recording',
      recError: 'Recorder unavailable: set General → UDE workspace to a folder containing tools/bin/ude.exe, save and restart DSH.',
      recHelp: 'Starts with the source/audio/codec above; a red dot and timer appear while recording.',
      fonts: 'Fonts',
      fontConfig: 'Configure local fonts',
      fontHelp: 'Scans installed fonts and renders readable bilingual sheets. AI review runs in an isolated subagent.',
      fontBuild: 'Build font sheets',
      fontBuilding: 'Building…',
      fontReviewing: 'Reviewing font pages…',
      fontIdle: 'Not built',
      fontReady: 'Built',
      fontFailed: 'Build failed',
      fontUnstable: 'Automatic review did not finish; the network may be unstable and the catalog is not ready.',
      fontRetry: 'Retry',
      freeNote: 'Lock off = direct tool calls; lock on = unified format + batch + manifest handoff.',
    }

    function useForm(getForm) {
      const form = getForm?.()
      const [snapshot, setSnapshot] = React.useState(() => form?.getSnapshot())
      React.useEffect(() => {
        if (!form) return undefined
        setSnapshot(form.getSnapshot())
        return form.subscribe(() => setSnapshot(form.getSnapshot()))
      }, [form])
      return [form, snapshot]
    }

    function Help({ text }) {
      if (!text) return null
      return h('span', {
        title: text,
        'aria-label': text,
        role: 'img',
        style: {
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          width: 14,
          height: 14,
          marginLeft: 5,
          borderRadius: 7,
          border: '1px solid var(--dsw-alias-label-tertiary)',
          color: 'var(--dsw-alias-label-tertiary)',
          fontSize: 10,
          lineHeight: 1,
          cursor: 'help',
          userSelect: 'none',
          verticalAlign: 'middle',
        },
      }, '?')
    }

    function Row({ label, help, hint, children }) {
      return h('div', {
        style: {
          display: 'grid',
          gridTemplateColumns: 'minmax(160px, 220px) minmax(0, 1fr)',
          gap: 16,
          alignItems: 'start',
          padding: '12px 0',
          borderBottom: '1px solid var(--dsw-alias-border-secondary)',
        },
      }, h('div', null,
        h('div', { style: { fontSize: 13, lineHeight: '20px', color: 'var(--dsw-alias-label-primary)' } },
          h('span', { style: { display: 'inline-flex', alignItems: 'center' } }, label, h(Help, { text: help }))),
        hint ? h('div', { style: { fontSize: 12, lineHeight: '18px', color: 'var(--dsw-alias-label-tertiary)', marginTop: 2 } }, hint) : null,
      ), h('div', { style: { minWidth: 0 } }, children))
    }

    function Section({ title, children }) {
      return h('section', { style: { marginBottom: 20 } },
        h('h3', { style: { margin: '0 0 4px', fontSize: 14, lineHeight: '22px', color: 'var(--dsw-alias-label-primary)' } }, title),
        children)
    }

    const inputStyle = {
      boxSizing: 'border-box',
      width: '100%',
      height: 32,
      padding: '0 8px',
      borderRadius: 'var(--dsw-radius-sm)',
      border: '1px solid var(--dsw-alias-border-secondary)',
      background: 'var(--dsw-alias-bg-layer-1)',
      color: 'var(--dsw-alias-label-primary)',
      font: 'inherit',
      fontSize: 13,
    }
    const buttonStyle = {
      height: 32,
      padding: '0 14px',
      borderRadius: 'var(--dsw-radius-sm)',
      border: '1px solid var(--dsw-alias-border-secondary)',
      background: 'var(--dsw-alias-bg-layer-1)',
      color: 'var(--dsw-alias-label-primary)',
      font: 'inherit',
      fontSize: 13,
      cursor: 'pointer',
    }
    const primaryStyle = { ...buttonStyle, background: 'var(--dsw-alias-label-primary)', color: 'var(--dsw-alias-bg-layer-1)', borderColor: 'var(--dsw-alias-label-primary)' }

    function UdeSettings({ getForm, t }) {
      const [form, snapshot] = useForm(getForm)
      const value = snapshot?.value && typeof snapshot.value === 'object' ? snapshot.value : {}
      const [draft, setDraft] = React.useState(value)
      const [status, setStatus] = React.useState('')
      const [checks, setChecks] = React.useState('')
      const [sources, setSources] = React.useState(null)
      const [sourceStatus, setSourceStatus] = React.useState('')
      const [recording, setRecording] = React.useState(null)
      const [recordingError, setRecordingError] = React.useState('')
      const [fontStatus, setFontStatus] = React.useState(null)
      const [cpStatus, setCpStatus] = React.useState(null)
      const [cpMessage, setCpMessage] = React.useState('')
      const revision = snapshot?.revision

      React.useEffect(() => { setDraft(value) }, [revision])

      const checkControlPlane = React.useCallback(async () => {
        setCpMessage(t('cpChecking'))
        try {
          const response = await fetch('http://127.0.0.1:43117/control-plane/status', { cache: 'no-store' })
          const payload = await response.json()
          setCpStatus(payload)
          setCpMessage(payload.online ? '' : (payload.error || t('cpOffline')))
        } catch (error) {
          setCpStatus({ ok: false, online: false, error: String(error?.message || error) })
          setCpMessage(t('cpOffline'))
        }
      }, [t])
      React.useEffect(() => { checkControlPlane() }, [checkControlPlane])

      const applyRemoteSettings = (remote) => {
        if (!remote || typeof remote !== 'object') return
        setDraft((current) => {
          const next = { ...current }
          const directKeys = [
            'workspace', 'output', 'cache', 'ffmpeg', 'vulkanDll',
            'designMode', 'planLock', 'blockStrategy', 'blockWorkers', 'blockMaxDepth', 'blockMaxWidth',
            'supervisionMode', 'maxLayersPerBlock', 'canvasPreset', 'cpuCores', 'gpuMode', 'gpuMemoryMb',
            'rtMode', 'rtIntensity', 'spp', 'assetRoots', 'imageProvider', 'videoProvider',
          ]
          for (const key of directKeys) {
            if (remote[key] !== undefined) next[key] = remote[key]
          }
          if (remote.concurrency && typeof remote.concurrency === 'object') {
            if (remote.concurrency.maxParallelWorkers !== undefined) next.maxParallelWorkers = remote.concurrency.maxParallelWorkers
            if (remote.concurrency.autoSpawnOnDispatch !== undefined) next.autoSpawnOnDispatch = remote.concurrency.autoSpawnOnDispatch
          }
          if (remote.roleRoutes && typeof remote.roleRoutes === 'object') {
            if (remote.roleRoutes.lead !== undefined) next.routeLead = remote.roleRoutes.lead
            if (remote.roleRoutes.specialist !== undefined) next.routeSpecialist = remote.roleRoutes.specialist
            if (remote.roleRoutes.blockDesigner !== undefined) next.routeBlockDesigner = remote.roleRoutes.blockDesigner
            if (remote.roleRoutes.blockExecutor !== undefined) next.routeBlockExecutor = remote.roleRoutes.blockExecutor
            if (remote.roleRoutes.reviewer !== undefined) next.routeReviewer = remote.roleRoutes.reviewer
            if (remote.roleRoutes.pm !== undefined) next.routePm = remote.roleRoutes.pm
          }
          if (remote.agentProfiles && typeof remote.agentProfiles === 'object') {
            const p = remote.agentProfiles
            if (p.pm?.harness !== undefined) next.routePm = p.pm.harness
            if (p.lead?.harness !== undefined) next.routeLead = p.lead.harness
            if (p.lead?.model !== undefined) next.modelLead = p.lead.model
            if (p.specialist?.harness !== undefined) next.routeSpecialist = p.specialist.harness
            if (p.specialist?.model !== undefined) next.modelSpecialist = p.specialist.model
            if (p.blockDesigner?.harness !== undefined) next.routeBlockDesigner = p.blockDesigner.harness
            if (p.blockDesigner?.model !== undefined) next.modelBlockDesigner = p.blockDesigner.model
            if (p.blockExecutor?.harness !== undefined) next.routeBlockExecutor = p.blockExecutor.harness
            if (p.blockExecutor?.model !== undefined) next.modelBlockExecutor = p.blockExecutor.model
            if (p.reviewer?.harness !== undefined) next.routeReviewer = p.reviewer.harness
            if (p.reviewer?.model !== undefined) next.modelReviewer = p.reviewer.model
          }
          if (remote.recording && typeof remote.recording === 'object') {
            if (remote.recording.source !== undefined) next.recordingSource = remote.recording.source
            if (remote.recording.audio !== undefined) next.recordingAudio = remote.recording.audio
            if (remote.recording.codec !== undefined) next.recordingCodec = remote.recording.codec
            if (remote.recording.bitrateKbps !== undefined) next.recordingBitrate = remote.recording.bitrateKbps
            if (remote.recording.output !== undefined) next.recordingOutput = remote.recording.output
            if (remote.recording.aiAllowed !== undefined) next.aiAllowed = remote.recording.aiAllowed
          }
          return next
        })
      }

      const pullControlPlane = async () => {
        setCpMessage('')
        try {
          const response = await fetch('http://127.0.0.1:43117/control-plane/pull', { method: 'POST' })
          const payload = await response.json()
          setCpStatus(payload)
          if (!payload.ok) {
            setCpMessage(`${t('cpFailed')} ${payload.error || ''}`.trim())
            return
          }
          applyRemoteSettings(payload.settings)
          setCpMessage(t('cpPulled'))
        } catch (error) {
          setCpMessage(`${t('cpFailed')} ${error?.message || error}`.trim())
        }
      }

      const normalizeMode = (raw) => {
        const value = String(raw || '').trim().toLowerCase()
        if (!value || value === 'rules') return 'simple'
        if (value === 'tool') return 'pro'
        return value
      }

      const startControlPlane = async ({ openStudio = false } = {}) => {
        setCpMessage(t('cpStarting'))
        try {
          const url = openStudio
            ? 'http://127.0.0.1:43117/control-plane/ensure?open=1'
            : 'http://127.0.0.1:43117/control-plane/ensure'
          const response = await fetch(url, { method: 'POST' })
          const payload = await response.json()
          setCpStatus(payload)
          if (!payload.ok) {
            setCpMessage(`${t('cpFailed')} ${payload.error || ''}`.trim())
            return
          }
          setCpMessage(payload.started ? t('cpStarted') : '')
          if (openStudio && payload.studioUrl) {
            window.open(payload.studioUrl, '_blank', 'noreferrer')
          }
        } catch (error) {
          setCpMessage(`${t('cpFailed')} ${error?.message || error}`.trim())
        }
      }

      const stopControlPlane = async () => {
        setCpMessage(t('cpStopping'))
        try {
          const response = await fetch('http://127.0.0.1:43117/control-plane/stop', { method: 'POST' })
          const payload = await response.json()
          setCpStatus((current) => ({ ...(current || {}), online: false, ok: payload.ok }))
          setCpMessage(payload.ok ? t('cpStopped') : `${t('cpFailed')} ${payload.error || ''}`.trim())
        } catch (error) {
          setCpMessage(`${t('cpFailed')} ${error?.message || error}`.trim())
        }
      }

      const pushControlPlane = async () => {
        setCpMessage('')
        try {
          const body = {
            workspace: draft.workspace || '',
            output: draft.output || '',
            cache: draft.cache || '',
            ffmpeg: draft.ffmpeg || '',
            vulkanDll: draft.vulkanDll || '',
            designMode: normalizeMode(draft.designMode),
            planLock: draft.planLock !== false,
            blockStrategy: draft.blockStrategy || 'single',
            blockWorkers: draft.blockWorkers ?? 3,
            blockMaxDepth: draft.blockMaxDepth ?? 3,
            blockMaxWidth: draft.blockMaxWidth ?? 5,
            supervisionMode: draft.supervisionMode || 'auto',
            maxLayersPerBlock: draft.maxLayersPerBlock ?? 65,
            concurrency: {
              maxParallelWorkers: draft.maxParallelWorkers ?? 3,
              autoSpawnOnDispatch: draft.autoSpawnOnDispatch === true,
            },
            roleRoutes: {
              lead: draft.routeLead || 'dsh',
              specialist: draft.routeSpecialist || 'dsh',
              blockDesigner: draft.routeBlockDesigner || 'dsh',
              blockExecutor: draft.routeBlockExecutor || 'dsh',
              reviewer: draft.routeReviewer || 'dsh',
              pm: draft.routePm || 'dsh',
            },
            agentProfiles: {
              pm: { harness: draft.routePm || 'dsh' },
              lead: { harness: draft.routeLead || 'dsh', model: draft.modelLead || '' },
              specialist: { harness: draft.routeSpecialist || 'dsh', model: draft.modelSpecialist || '' },
              blockDesigner: { harness: draft.routeBlockDesigner || 'dsh', model: draft.modelBlockDesigner || '' },
              blockExecutor: { harness: draft.routeBlockExecutor || 'dsh', model: draft.modelBlockExecutor || '' },
              reviewer: { harness: draft.routeReviewer || 'dsh', model: draft.modelReviewer || '' },
            },
            canvasPreset: draft.canvasPreset || '1080p',
            cpuCores: draft.cpuCores ?? 8,
            gpuMode: draft.gpuMode || 'auto',
            gpuMemoryMb: draft.gpuMemoryMb ?? 4096,
            rtMode: draft.rtMode || 'off',
            rtIntensity: draft.rtIntensity ?? 0.5,
            spp: draft.spp ?? 16,
            recording: {
              source: draft.recordingSource || 'desktop',
              audio: draft.recordingAudio || 'none',
              codec: draft.recordingCodec || 'h264',
              bitrateKbps: draft.recordingBitrate ?? 12000,
              output: draft.recordingOutput || 'output/recordings',
              aiAllowed: draft.aiAllowed === true,
            },
            assetRoots: Array.isArray(draft.assetRoots) ? draft.assetRoots : [],
            imageProvider: draft.imageProvider || '',
            videoProvider: draft.videoProvider || '',
          }
          const response = await fetch('http://127.0.0.1:43117/control-plane/push', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body),
          })
          const payload = await response.json()
          setCpStatus(payload)
          if (!payload.ok) {
            setCpMessage(`${t('cpFailed')} ${payload.error || ''}`.trim())
            return
          }
          setCpMessage(t('cpPushed'))
        } catch (error) {
          setCpMessage(`${t('cpFailed')} ${error?.message || error}`.trim())
        }
      }

      const loadSources = React.useCallback(async () => {
        setSourceStatus(t('scanning'))
        try {
          const response = await fetch('http://127.0.0.1:43117/sources', { cache: 'no-store' })
          if (!response.ok) throw new Error(`HTTP ${response.status}`)
          const payload = await response.json()
          setSources(payload)
          setSourceStatus('')
        } catch (error) {
          console.error('UDE sources bridge failed', error)
          setSourceStatus(t('sourceFailed'))
        }
      }, [t])
      React.useEffect(() => { loadSources() }, [loadSources])

      const refreshFonts = React.useCallback(async () => {
        try {
          const response = await fetch('http://127.0.0.1:43117/fonts/status', { cache: 'no-store' })
          const payload = await response.json()
          setFontStatus(payload)
        } catch { /* bridge may start later */ }
      }, [])
      React.useEffect(() => {
        let disposed = false
        const tick = async () => {
          if (disposed) return
          await refreshFonts()
        }
        tick()
        const timer = setInterval(tick, 1500)
        return () => { disposed = true; clearInterval(timer) }
      }, [refreshFonts])

      const startFonts = async () => {
        try {
          await fetch('http://127.0.0.1:43117/fonts/build', { method: 'POST' })
          await refreshFonts()
        } catch (error) {
          console.error('UDE font catalog build failed', error)
        }
      }

      const refreshRecording = React.useCallback(async () => {
        try {
          const response = await fetch('http://127.0.0.1:43117/recording/status', { cache: 'no-store' })
          const payload = await response.json()
          setRecording(payload.recording ? payload : null)
          if (payload.recording) setRecordingError('')
          return payload
        } catch {
          setRecording((current) => current)
          return null
        }
      }, [])
      React.useEffect(() => {
        let disposed = false
        const tick = async () => {
          if (disposed) return
          await refreshRecording()
        }
        tick()
        const timer = setInterval(tick, 1000)
        return () => { disposed = true; clearInterval(timer) }
      }, [refreshRecording])

      const startRecording = async () => {
        setRecordingError('')
        try {
          const response = await fetch('http://127.0.0.1:43117/recording/start', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              source: draft.recordingSource,
              audio: draft.recordingAudio === 'none' ? undefined : draft.recordingAudio,
              fps: 30,
              codec: draft.recordingCodec,
              bitrateKbps: draft.recordingBitrate,
              outputDir: draft.recordingOutput,
            }),
          })
          const payload = await response.json()
          if (!payload.ok) throw new Error(payload.error || 'start failed')
          await refreshRecording()
        } catch (error) {
          console.error('UDE recording start failed', error)
          setRecordingError(`${t('recError')} ${error?.message || ''}`.trim())
        }
      }
      const stopRecording = async () => {
        try {
          const response = await fetch('http://127.0.0.1:43117/recording/stop', { method: 'POST' })
          const payload = await response.json()
          if (!payload.ok) throw new Error(payload.error || 'stop failed')
          setRecording(null)
          await refreshRecording()
        } catch (error) {
          console.error('UDE recording stop failed', error)
          setRecordingError(t('recError'))
        }
      }
      const formatElapsed = (ms) => {
        const total = Math.max(0, Math.floor((ms || 0) / 1000))
        const hours = Math.floor(total / 3600)
        const minutes = Math.floor((total % 3600) / 60)
        const seconds = total % 60
        return `${hours > 0 ? `${hours}:` : ''}${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
      }

      if (!form) {
        return h('div', { style: { padding: 16, color: 'var(--dsw-alias-state-error-primary)', fontSize: 13 } }, t('unavailable'))
      }

      const set = (key, next) => setDraft((current) => ({ ...current, [key]: next }))
      const dirty = Object.keys(draft).some((key) => JSON.stringify(draft[key]) !== JSON.stringify(value[key]))
      const writable = snapshot?.writable !== false

      const save = async () => {
        setStatus('')
        try {
          const ops = Object.keys(draft)
            .filter((key) => JSON.stringify(draft[key]) !== JSON.stringify(value[key]))
            .map((key) => ({ op: 'set', path: [key], value: draft[key] }))
          if (ops.length === 0) { setStatus(t('clean')); return }
          if (typeof form.mutate === 'function') {
            const ok = await form.mutate(ops)
            if (!ok) throw new Error('Host rejected the write')
          } else {
            for (const op of ops) await form.set(op.path[0], op.value)
          }
          setStatus(t('saved'))
        } catch (error) {
          console.error('UDE settings save failed', error)
          setStatus(t('failed'))
        }
      }

      const runChecks = async () => {
        const errors = []
        if (!Number.isInteger(Number(draft.cpuCores)) || Number(draft.cpuCores) < 1) errors.push('CPU cores must be >= 1')
        if (!Number.isInteger(Number(draft.gpuMemoryMb)) || Number(draft.gpuMemoryMb) < 64) errors.push('GPU memory budget must be an integer >= 64 MB')
        if (!Number.isFinite(Number(draft.rtIntensity)) || Number(draft.rtIntensity) < 0 || Number(draft.rtIntensity) > 1) errors.push('RT intensity must be 0..1')
        if (!Number.isInteger(Number(draft.spp)) || Number(draft.spp) < 1) errors.push('SPP must be >= 1')
        if (!String(draft.recordingOutput || '').trim()) errors.push('Recording output folder is required')
        let gpu = 'WebGPU not exposed to this page'
        try {
          if (navigator.gpu?.requestAdapter) {
            const adapter = await navigator.gpu.requestAdapter()
            gpu = adapter ? (adapter.info?.description || adapter.info?.vendor || 'WebGPU adapter available') : 'No WebGPU adapter'
          }
        } catch (error) {
          gpu = `WebGPU check failed: ${error?.message || error}`
        }
        setChecks(errors.length ? `${t('checksFailed')} ${errors.join('; ')} | ${gpu}` : `${t('checksOk')} ${gpu}`)
      }

      const number = (key, min, max, step) => h('input', {
        type: 'number', min, max, step, value: draft[key] ?? '', style: inputStyle,
        onChange: (event) => set(key, Number(event.target.value)),
      })
      const text = (key, placeholder) => h('input', {
        type: 'text', value: draft[key] ?? '', placeholder, style: inputStyle,
        onChange: (event) => set(key, event.target.value),
      })
      const sourceOptions = [
        ...(sources?.displays || [{ id: 'desktop', name: 'Entire desktop' }]),
        ...(sources?.windows || []),
      ]
      if (draft.recordingSource && !sourceOptions.some((option) => option.id === draft.recordingSource)) {
        sourceOptions.push({ id: draft.recordingSource, name: draft.recordingSource })
      }
      const audioOptions = sources?.audio || [{ id: 'none', name: 'No audio' }]
      if (draft.recordingAudio && !audioOptions.some((option) => option.id === draft.recordingAudio)) {
        audioOptions.push({ id: draft.recordingAudio, name: draft.recordingAudio })
      }
      const sourceLabel = (option) => {
        if (option.id === 'desktop') return t('mode.desktop')
        if (option.id === 'none') return t('mode.audioNone')
        return option.name || option.id
      }
      const sourceSelect = (key, options) => h('select', {
        value: draft[key] ?? options[0]?.id ?? '', style: inputStyle,
        onChange: (event) => set(key, event.target.value),
      }, options.map((option) => h('option', { key: option.id, value: option.id }, sourceLabel(option))))
      const select = (key, options, afterChange) => h('select', {
        value: draft[key] ?? options[0][0], style: inputStyle,
        onChange: (event) => {
          const value = event.target.value
          set(key, value)
          if (afterChange) afterChange(value)
        },
      }, options.map(([id, label]) => h('option', { key: id, value: id }, label)))

      const normalizedDesignMode = normalizeMode(draft.designMode)
      return h('div', { style: { padding: '4px 4px 32px', color: 'var(--dsw-alias-label-primary)' } },
        h('div', { style: { fontSize: 20, lineHeight: '28px', marginBottom: 4 } }, t('title')),
        h('div', { style: { fontSize: 13, lineHeight: '20px', color: 'var(--dsw-alias-label-secondary)', marginBottom: 16 } }, t('intro')),

        h(Section, { title: t('general') },
          h(Row, { label: t('workspace'), help: t('help.workspace') }, text('workspace', 'workspace path')),
          h(Row, { label: t('output'), help: t('help.output') }, text('output', 'output')),
          h(Row, { label: t('cache'), help: t('help.cache') }, text('cache', 'output/cache')),
          h(Row, { label: t('ffmpeg'), help: t('help.ffmpeg') }, text('ffmpeg', 'tools/bin/ffmpeg.exe')),
          h(Row, { label: t('vulkan'), help: t('help.vulkan') }, text('vulkanDll', 'tools/bin/ude_vulkan_3d.dll'))),

        h(Section, { title: t('design') },
          h(Row, { label: t('designMode'), help: t('help.designMode'), hint: t('designHint') },
            h('select', {
              value: ['simple', 'pro', 'free'].includes(normalizedDesignMode) ? normalizedDesignMode : 'simple',
              style: inputStyle,
              onChange: (event) => set('designMode', event.target.value),
            }, [
              ['simple', t('mode.simple')],
              ['pro', t('mode.pro')],
              ['free', t('mode.free')],
            ].map(([id, label]) => h('option', { key: id, value: id }, label)))),
          h(Row, { label: t('planLock'), help: t('help.planLock'), hint: t('freeNote') },
            h('label', { style: { display: 'flex', alignItems: 'center', gap: 8, fontSize: 13 } },
              h('input', {
                type: 'checkbox',
                checked: Boolean(draft.planLock),
                onChange: (event) => set('planLock', event.target.checked),
              }),
              draft.planLock ? t('mode.on') : t('mode.off'))),
          h(Row, { label: t('blockStrategy'), help: t('help.blockStrategy'), hint: t('strategyNote') },
            select('blockStrategy', [
              ['single', t('strategySingle')],
              ['pool', t('strategyPool')],
              ['split', t('strategySplit')],
            ])),
          h(Row, { label: t('supervisionMode'), help: t('help.supervisionMode') },
            select('supervisionMode', [
              ['auto', t('sup.auto')],
              ['confirm_lead', t('sup.confirmLead')],
              ['confirm_final', t('sup.confirmFinal')],
            ])),
          h(Row, { label: t('maxLayersPerBlock'), help: t('help.maxLayersPerBlock') },
            number('maxLayersPerBlock', 10, 200, 1))),

        h(Section, { title: t('controlPlane') },
          h(Row, { label: t('controlPlaneUrl'), help: t('help.controlPlaneUrl'), hint: t('cpSyncHint') },
            text('controlPlaneUrl', 'http://127.0.0.1:43120')),
          h(Row, { label: t('controlPlane'), hint: cpMessage || undefined },
            h('div', { style: { display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' } },
              h('span', {
                style: {
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                  padding: '2px 8px',
                  borderRadius: 999,
                  fontSize: 12,
                  border: '1px solid var(--dsw-alias-border-secondary)',
                  color: cpStatus?.online ? '#10B981' : 'var(--dsw-alias-label-secondary)',
                },
              },
                h('span', {
                  style: {
                    width: 6,
                    height: 6,
                    borderRadius: 3,
                    background: cpStatus?.online ? '#10B981' : '#9CA3AF',
                    display: 'inline-block',
                  },
                }),
                cpStatus?.online ? t('cpOnline') : t('cpOffline')),
              h('button', { type: 'button', style: buttonStyle, onClick: () => startControlPlane({ openStudio: false }) }, t('cpStart')),
              h('button', { type: 'button', style: buttonStyle, onClick: stopControlPlane }, t('cpStop')),
              h('button', { type: 'button', style: buttonStyle, onClick: checkControlPlane }, t('cpCheck')),
              h('button', { type: 'button', style: buttonStyle, onClick: pullControlPlane }, t('cpPull')),
              h('button', { type: 'button', style: primaryStyle, onClick: pushControlPlane }, t('cpPush')),
              h('button', { type: 'button', style: buttonStyle, onClick: () => startControlPlane({ openStudio: true }) }, t('cpOpenStudio'))))),

        h(Section, { title: t('concurrency') },
          h(Row, { label: t('maxParallelWorkers'), help: t('help.maxParallelWorkers') }, number('maxParallelWorkers', 1, 12, 1)),
          h(Row, { label: t('autoSpawnOnDispatch'), help: t('help.autoSpawnOnDispatch') }, h('input', {
            type: 'checkbox', checked: Boolean(draft.autoSpawnOnDispatch),
            onChange: (event) => set('autoSpawnOnDispatch', event.target.checked),
          }))),

        h(Section, { title: t('roleRoutes') },
          h(Row, { label: t('routeLead'), help: t('help.route'), hint: t('roleRoutesHint') }, text('routeLead', 'dsh')),
          h(Row, { label: t('modelLead'), help: t('help.model') }, text('modelLead', 'default')),
          h(Row, { label: t('routeSpecialist'), help: t('help.route') }, text('routeSpecialist', 'dsh')),
          h(Row, { label: t('modelSpecialist'), help: t('help.model') }, text('modelSpecialist', 'default')),
          h(Row, { label: t('routeBlockDesigner'), help: t('help.route') }, text('routeBlockDesigner', 'dsh')),
          h(Row, { label: t('modelBlockDesigner'), help: t('help.model') }, text('modelBlockDesigner', 'default')),
          h(Row, { label: t('routeBlockExecutor'), help: t('help.route') }, text('routeBlockExecutor', 'dsh')),
          h(Row, { label: t('modelBlockExecutor'), help: t('help.model') }, text('modelBlockExecutor', 'default')),
          h(Row, { label: t('routeReviewer'), help: t('help.route') }, text('routeReviewer', 'dsh')),
          h(Row, { label: t('modelReviewer'), help: t('help.model') }, text('modelReviewer', 'default')),
          h(Row, { label: t('routePm'), help: t('help.route') }, text('routePm', 'dsh'))),

        h(Section, { title: t('performance') },
          h(Row, { label: t('cpu'), help: t('help.cpu') }, number('cpuCores', 1, 64, 1)),
          h(Row, { label: t('gpu'), help: t('help.gpu') }, select('gpuMode', [['auto', t('mode.auto')], ['discrete', t('mode.discrete')], ['integrated', t('mode.integrated')]])),
          h(Row, { label: t('gpuMemory'), help: t('help.gpuMemory') }, number('gpuMemoryMb', 64, 65536, 64)),
          h(Row, { label: t('rtMode'), help: t('help.rtMode') }, select('rtMode', [['off', t('mode.rt.off')], ['engine', t('mode.rt.engine')], ['vulkan', t('mode.rt.vulkan')]])),
          h(Row, { label: t('rtIntensity'), help: t('help.rtIntensity'), hint: t('hint.blend') }, h('input', {
            type: 'range', min: 0, max: 1, step: 0.05, value: draft.rtIntensity ?? 0.5,
            onChange: (event) => set('rtIntensity', Number(event.target.value)),
          }), h('span', { style: { fontSize: 12, color: 'var(--dsw-alias-label-secondary)' } }, String(draft.rtIntensity ?? 0.5))),
          h(Row, { label: t('spp'), help: t('help.spp') }, number('spp', 1, 4096, 1)),
          h(Row, { label: t('canvas'), help: t('help.canvas') }, select('canvasPreset', [['1080p', '1080p'], ['4k', '4K']]))),

        h(Section, { title: t('recording') },
          h(Row, { label: t('recSource'), help: t('help.recSource'), hint: sourceStatus || undefined },
            h('div', { style: { display: 'flex', gap: 8, alignItems: 'center' } },
              sourceSelect('recordingSource', sourceOptions),
              h('button', { type: 'button', style: buttonStyle, onClick: loadSources }, t('refreshSources')))),
          h(Row, { label: t('recAudio'), help: t('help.recAudio'), hint: sourceStatus || undefined },
            sourceSelect('recordingAudio', audioOptions)),
          h(Row, { label: t('recCodec'), help: t('help.recCodec') }, select('recordingCodec', [['h264', 'h264'], ['h265', 'h265'], ['vp9', 'vp9'], ['prores', 'prores']])),
          h(Row, { label: t('recBitrate'), help: t('help.recBitrate') }, number('recordingBitrate', 100, 100000, 100)),
          h(Row, { label: t('recOutput'), help: t('help.recOutput') }, text('recordingOutput', 'output/recordings')),
          h(Row, { label: t('aiAllowed'), help: t('help.aiAllowed') }, h('input', {
            type: 'checkbox', checked: Boolean(draft.aiAllowed),
            onChange: (event) => set('aiAllowed', event.target.checked),
          })),
          h(Row, { label: t('recControl'), help: t('recHelp'), hint: recordingError || undefined },
            h('div', { style: { display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' } },
              recording
                ? h('span', { style: { display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 13 } },
                    h('span', { style: { width: 8, height: 8, borderRadius: 4, background: '#EF4444', display: 'inline-block' } }),
                    `${t('recActive')} ${formatElapsed(recording.elapsedMs)}`)
                : h('span', { style: { fontSize: 13, color: 'var(--dsw-alias-label-secondary)' } }, t('recIdle')),
              h('button', {
                type: 'button', style: primaryStyle, disabled: Boolean(recording),
                onClick: startRecording,
              }, t('startRec')),
              h('button', {
                type: 'button', style: buttonStyle, disabled: !recording,
                onClick: stopRecording,
              }, t('stopRec')),
              recording?.path ? h('span', { style: { fontSize: 11, color: 'var(--dsw-alias-label-tertiary)', maxWidth: 240, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' } }, recording.path) : null))),

        h(Section, { title: t('fonts') },
          h(Row, { label: t('fontConfig'), help: t('fontHelp'), hint: fontStatus?.job?.error || undefined },
            h('div', { style: { display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' } },
              h('button', {
                type: 'button', style: primaryStyle,
                disabled: fontStatus?.job?.status === 'running' || fontStatus?.job?.status === 'reviewing',
                onClick: startFonts,
              }, fontStatus?.job?.status === 'reviewing' ? t('fontBuilding') : t('fontBuild')),
              h('span', { style: { fontSize: 13, color: 'var(--dsw-alias-label-secondary)' } },
                fontStatus?.job?.status === 'reviewing'
                  ? `${t('fontReviewing')} ${fontStatus.reviewed || 0}/${fontStatus.total || 0}`
                  : fontStatus?.job?.status === 'running'
                  ? t('fontBuilding')
                  : fontStatus?.job?.status === 'failed'
                    ? `${t('fontFailed')} ${fontStatus?.job?.error || ''}`.trim()
                    : fontStatus?.familyCount
                      ? `${t('fontReady')} · ${fontStatus.familyCount} families / ${fontStatus.pageCount} pages`
                      : t('fontIdle')),
              fontStatus?.directory ? h('span', { style: { fontSize: 11, color: 'var(--dsw-alias-label-tertiary)', maxWidth: 260, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' } }, fontStatus.directory) : null)),
          (fontStatus?.networkUnstable || (fontStatus?.phase === 'failed' && fontStatus?.failure))
            ? h('div', { style: { marginTop: 10, padding: 10, borderRadius: 'var(--dsw-radius-sm)', border: '1px solid var(--dsw-alias-state-warning-primary)' } },
                h('div', { style: { fontSize: 12, color: 'var(--dsw-alias-state-warning-primary)', marginBottom: 6 } }, t('fontUnstable')),
                h('div', { style: { fontSize: 11, color: 'var(--dsw-alias-label-tertiary)', marginBottom: 8, wordBreak: 'break-word' } }, fontStatus?.failure || ''),
                h('button', {
                  type: 'button', style: buttonStyle,
                  disabled: fontStatus?.job?.status === 'running' || fontStatus?.job?.status === 'reviewing',
                  onClick: startFonts,
                }, t('fontRetry')))
            : null),

        h(Section, { title: t('assets') },
          h(Row, { label: t('assetRoots'), help: t('help.assetRoots') }, h('textarea', {
            value: Array.isArray(draft.assetRoots) ? draft.assetRoots.join('\\n') : '',
            rows: 3, style: { ...inputStyle, height: 'auto', padding: 8, resize: 'vertical' },
            onChange: (event) => set('assetRoots', event.target.value.split('\\n').map((line) => line.trim()).filter(Boolean)),
          }))),

        h(Section, { title: t('ai') },
          h(Row, { label: t('imageProvider'), help: t('help.provider') }, text('imageProvider', 'cli or provider id')),
          h(Row, { label: t('videoProvider'), help: t('help.provider') }, text('videoProvider', 'cli or provider id'))),

        h(Section, { title: t('tests') },
          h('div', { style: { display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' } },
            h('button', { type: 'button', style: buttonStyle, onClick: runChecks }, t('runTests')),
            h('span', { style: { fontSize: 12, color: 'var(--dsw-alias-label-secondary)' } }, checks))),

        h('div', { style: { display: 'flex', alignItems: 'center', gap: 12, marginTop: 20 } },
          h('button', { type: 'button', style: primaryStyle, disabled: !writable || !dirty, onClick: save }, t('save')),
          h('span', { style: { fontSize: 12, color: dirty ? 'var(--dsw-alias-state-warning-primary)' : 'var(--dsw-alias-label-tertiary)' } },
            dirty ? t('dirty') : t('clean')),
          h('span', { style: { fontSize: 12, color: 'var(--dsw-alias-label-secondary)' } }, status)),
        h('div', { style: { marginTop: 8, fontSize: 12, color: 'var(--dsw-alias-label-tertiary)' } }, t('restart')))
    }

    function apply(ctx) {
      const t = ctx.locale.bind(NS)
      ctx.effect(() => ctx.locale.register(NS, {
        zh, 'zh-CN': zh, 'zh-Hant': zh,
        en, 'en-US': en, 'en-GB': en,
        ja: en, es: en, fr: en, de: en, ru: en, pt: en,
      }), 'ude-settings: dictionaries')
      ctx.slots.inject('settings.section', () => ctx.slots.register({
        name: 'settings.section',
        id: 'ude',
        order: 35,
        label: () => t('nav'),
        locale: NS,
        inject: () => ({ getForm: () => {
          const primary = ctx.configForms.get('ude-settings')
          const primaryState = primary.getSnapshot()
          if (primaryState.value !== undefined || primaryState.status === 'ready') return primary
          const entry = ctx.configForms.get('include:ude-settings')
          const entryState = entry.getSnapshot()
          if (entryState.value !== undefined || entryState.status === 'ready') return entry
          return primary
        } }),
      }, UdeSettings))
    }

    return { inject: ['slots', 'locale', 'configForms'], apply }
  },
})
