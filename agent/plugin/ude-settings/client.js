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
      cpu: 'CPU 核心数',
      gpu: 'GPU 选择',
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
      freeNote: '自由模式仍要求先写架构；区别是强制程度。',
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
      cpu: 'CPU cores',
      gpu: 'GPU selection',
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
      freeNote: 'Free mode still requires an architecture note; only enforcement differs.',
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

    function Row({ label, hint, children }) {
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
        h('div', { style: { fontSize: 13, lineHeight: '20px', color: 'var(--dsw-alias-label-primary)' } }, label),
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
      const revision = snapshot?.revision

      React.useEffect(() => { setDraft(value) }, [revision])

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
      const sourceSelect = (key, options) => h('select', {
        value: draft[key] ?? options[0]?.id ?? '', style: inputStyle,
        onChange: (event) => set(key, event.target.value),
      }, options.map((option) => h('option', { key: option.id, value: option.id }, option.name || option.id)))
      const select = (key, options) => h('select', {
        value: draft[key] ?? options[0][0], style: inputStyle,
        onChange: (event) => set(key, event.target.value),
      }, options.map(([id, label]) => h('option', { key: id, value: id }, label)))

      return h('div', { style: { padding: '4px 4px 32px', color: 'var(--dsw-alias-label-primary)' } },
        h('div', { style: { fontSize: 20, lineHeight: '28px', marginBottom: 4 } }, t('title')),
        h('div', { style: { fontSize: 13, lineHeight: '20px', color: 'var(--dsw-alias-label-secondary)', marginBottom: 16 } }, t('intro')),

        h(Section, { title: t('general') },
          h(Row, { label: t('workspace') }, text('workspace', 'workspace path')),
          h(Row, { label: t('output') }, text('output', 'output')),
          h(Row, { label: t('cache') }, text('cache', 'output/cache')),
          h(Row, { label: t('ffmpeg') }, text('ffmpeg', 'tools/bin/ffmpeg.exe')),
          h(Row, { label: t('vulkan') }, text('vulkanDll', 'tools/bin/ude_vulkan_3d.dll'))),

        h(Section, { title: t('design') },
          h(Row, { label: t('designMode'), hint: t('designHint') },
            select('designMode', [['rules', 'rules'], ['free', 'free'], ['superagent', 'superagent']])),
          h(Row, { label: t('planLock'), hint: t('freeNote') },
            h('label', { style: { display: 'flex', alignItems: 'center', gap: 8, fontSize: 13 } },
              h('input', { type: 'checkbox', checked: Boolean(draft.planLock), onChange: (event) => set('planLock', event.target.checked) }),
              draft.planLock ? 'on' : 'off'))),

        h(Section, { title: t('performance') },
          h(Row, { label: t('cpu') }, number('cpuCores', 1, 64, 1)),
          h(Row, { label: t('gpu') }, select('gpuMode', [['auto', 'auto'], ['discrete', 'discrete'], ['integrated', 'integrated']])),
          h(Row, { label: t('rtMode') }, select('rtMode', [['off', 'off'], ['engine', 'engine'], ['vulkan', 'vulkan']])),
          h(Row, { label: t('rtIntensity'), hint: '0..1 blend' }, h('input', {
            type: 'range', min: 0, max: 1, step: 0.05, value: draft.rtIntensity ?? 0.5,
            onChange: (event) => set('rtIntensity', Number(event.target.value)),
          }), h('span', { style: { fontSize: 12, color: 'var(--dsw-alias-label-secondary)' } }, String(draft.rtIntensity ?? 0.5))),
          h(Row, { label: t('spp') }, number('spp', 1, 4096, 1)),
          h(Row, { label: t('canvas') }, select('canvasPreset', [['1080p', '1080p'], ['4k', '4K']]))),

        h(Section, { title: t('recording') },
          h(Row, { label: t('recSource'), hint: sourceStatus || undefined },
            h('div', { style: { display: 'flex', gap: 8, alignItems: 'center' } },
              sourceSelect('recordingSource', sourceOptions),
              h('button', { type: 'button', style: buttonStyle, onClick: loadSources }, t('refreshSources')))),
          h(Row, { label: t('recAudio'), hint: sourceStatus || undefined },
            sourceSelect('recordingAudio', audioOptions)),
          h(Row, { label: t('recCodec') }, select('recordingCodec', [['h264', 'h264'], ['h265', 'h265'], ['vp9', 'vp9'], ['prores', 'prores']])),
          h(Row, { label: t('recBitrate') }, number('recordingBitrate', 100, 100000, 100)),
          h(Row, { label: t('recOutput') }, text('recordingOutput', 'output/recordings')),
          h(Row, { label: t('aiAllowed') }, h('input', {
            type: 'checkbox', checked: Boolean(draft.aiAllowed),
            onChange: (event) => set('aiAllowed', event.target.checked),
          }))),

        h(Section, { title: t('assets') },
          h(Row, { label: t('assetRoots') }, h('textarea', {
            value: Array.isArray(draft.assetRoots) ? draft.assetRoots.join('\\n') : '',
            rows: 3, style: { ...inputStyle, height: 'auto', padding: 8, resize: 'vertical' },
            onChange: (event) => set('assetRoots', event.target.value.split('\\n').map((line) => line.trim()).filter(Boolean)),
          }))),

        h(Section, { title: t('ai') },
          h(Row, { label: t('imageProvider') }, text('imageProvider', 'cli or provider id')),
          h(Row, { label: t('videoProvider') }, text('videoProvider', 'cli or provider id'))),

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
      ctx.effect(() => ctx.locale.register(NS, { zh, en }), 'ude-settings: dictionaries')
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
