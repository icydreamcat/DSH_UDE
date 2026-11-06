/**
 * ude-policy — resident UDE working contract as one system-prompt section.
 *
 * The text is supplied by the composition as `config.text` so it can be revised
 * without baking a stale copy into this module. The module only consumes the
 * `systemPrompt` registry; it publishes no service.
 */

export const inject = ['systemPrompt']

const SECTION_NAME = 'ude:working-policy'
const PERSONA_ORDER_ANCHOR = 'DEPLOYMENT_PERSONA_PREFIX'
const POLICY_ORDER_OFFSET = 100

export function apply(ctx, config) {
  const text = config === undefined ? undefined : config.text
  if (typeof text !== 'string' || text.trim() === '') {
    throw new Error('ude-policy: config.text must be a non-empty string')
  }
  if (text.includes('{{')) {
    throw new Error('ude-policy: config.text must not contain "{{" (prompt variables)')
  }
  ctx.effect(
    () =>
      ctx.systemPrompt.section({
        name: SECTION_NAME,
        order: ctx.systemPrompt.getSectionOrder(PERSONA_ORDER_ANCHOR) + POLICY_ORDER_OFFSET,
        text,
      }),
    'ude-policy.section()',
  )
}
