import { expect, test } from '@playwright/test'
import { digestMissed, limitDigest, DIGEST_MAX } from '../src/journalDigest'
import type { JournalEvent } from '../src/journal'

// What a page that was away is told, without a browser: the events missed become a few sentences (keys and parameters), never raw events.

let seq = 0
const at = (hhmm: string) => `2026-12-15T${hhmm}:00Z`
const ev = (event: string, hhmm: string, detail: Record<string, unknown> | null = {}, severity: JournalEvent['severity'] = 'info'): JournalEvent => ({ seq: ++seq, t: at(hhmm), event, severity, detail })
const fmt = (iso: string) => iso.slice(11, 16)
const notice = (hhmm: string, level: string, text: string, key?: string, params?: Record<string, unknown>) => ev('notice', hhmm, { level, text, ...(key ? { key, params } : {}) }, level === 'error' ? 'error' : 'warn')
const keys = (l: ReturnType<typeof digestMissed>) => l.map((x) => x.key)

test('one line per kind, with how many times and when', () => {
  const l = digestMissed([ev('guiding_diverged', '10:17'), ev('guiding_diverged', '10:52'), ev('guiding_diverged', '11:30')], 0, fmt)
  expect(l).toHaveLength(1)
  expect(l[0].key).toBe('awaydigest.guiding_diverged')
  expect(l[0].params).toEqual({ count: 3, first: '10:17', last: '11:30' })
})

test('a single occurrence has a count of one (the page picks the singular form)', () => {
  const l = digestMissed([ev('tracking_lost', '09:00')], 0, fmt)
  expect(l[0].params.count).toBe(1)
})

test('errors first, then warnings, then the rest; the order of first occurrence inside a class', () => {
  const l = digestMissed([
    ev('stack_done', '08:00'), ev('usb_trouble', '08:10'), ev('flip_done', '08:20'), ev('capture_end', '08:30', { note: 'failed' }, 'error'),
    ev('tracking_lost', '08:40'), ev('capture_end', '08:50', { note: 'saved' }),
  ], 0, fmt)
  expect(keys(l)).toEqual(['awaydigest.capture_failed', 'awaydigest.usb_trouble', 'awaydigest.tracking_lost', 'awaydigest.stacks_done', 'awaydigest.flip_done', 'awaydigest.capture_saved'])
  expect(l.map((x) => x.severity)).toEqual(['error', 'warn', 'warn', 'info', 'info', 'info'])
})

test('the noise gives no line', () => {
  const noise = ['frame_gap', 'sun_predicted', 'memory', 'buffer_sized', 'mount_tracking_changed', 'mount_stop_confirmed', 'tracking_found', 'guiding_stop', 'capture_start', 'exposure', 'state', 'sample']
  expect(digestMissed(noise.map((n, i) => ev(n, `07:${String(i).padStart(2, '0')}`)), 0, fmt)).toEqual([])
})

test('an event kind nobody wrote a sentence for is ignored, never shown raw', () => {
  expect(digestMissed([ev('some_future_event', '07:00', { secret: 1 }), { seq: 99, t: at('07:01'), event: 'weird', detail: null }], 0, fmt)).toEqual([])
})

test('a stack counts, it is not listed one by one', () => {
  const l = digestMissed([ev('stack_done', '06:00'), ev('stack_done', '06:10'), ev('stack_done', '06:20', { output: 'x.fits' })], 0, fmt)
  expect(l).toHaveLength(1)
  expect(l[0].params).toEqual({ count: 3, first: '06:00', last: '06:20' })
})

test('a recording that failed is an error, one that was saved is not', () => {
  const l = digestMissed([ev('capture_end', '05:00', { note: 'saved' }), ev('capture_end', '05:10', { note: 'failed' }), ev('capture_end', '05:20', { note: 'captured; writing buffered frames to disk' })], 0, fmt)
  // the third is how a sequence or burst recording really ends: it counts as saved, with the first
  expect(l.map((x) => [x.key, x.severity, x.params.count])).toEqual([['awaydigest.capture_failed', 'error', 1], ['awaydigest.capture_saved', 'info', 2]])
})

test('a warning or an error notice keeps the server\'s own key, parameters and text; an information notice is dropped', () => {
  const l = digestMissed([notice('04:00', 'warning', 'The power supply is too weak.', 'notice.the_power_supply_is_too_weak', {}), notice('04:05', 'error', 'The drive is full'), notice('04:06', 'info', 'Saved x')], 0, fmt)
  expect(l).toHaveLength(2)
  expect(l[0].severity).toBe('error')
  expect(l[0].notice).toEqual({ key: undefined, params: undefined, text: 'The drive is full' })
  expect(l[1].notice?.key).toBe('notice.the_power_supply_is_too_weak')
  expect(l[1].params).toMatchObject({ count: 1, first: '04:00' })
})

test('the same notice twice is one line, different parameters are two', () => {
  const l = digestMissed([notice('03:00', 'warning', 'Buffer 85%', 'k.buf', { pct: 85 }), notice('03:10', 'warning', 'Buffer 85%', 'k.buf', { pct: 85 }), notice('03:20', 'warning', 'Buffer 90%', 'k.buf', { pct: 90 })], 0, fmt)
  expect(l.map((x) => x.params.count)).toEqual([2, 1])
})

test('an event the server marked as an error raises its kind to an error', () => {
  expect(digestMissed([ev('usb_trouble', '02:00', {}, 'error')], 0, fmt)[0].severity).toBe('error')
})

test('events that were lost or not kept get one more line', () => {
  const l = digestMissed([ev('flip_done', '01:00')], 40, fmt)
  expect(l[l.length - 1]).toMatchObject({ key: 'awaydigest.not_kept', params: { count: 40 }, severity: 'info' })
  expect(digestMissed([], 0, fmt)).toEqual([])
})

test('at most DIGEST_MAX lines are listed, the rest is counted', () => {
  const kinds = ['guiding_diverged', 'guiding_start', 'calibration_done', 'calibration_failed', 'tracking_lost', 'frames_dropped', 'stack_done', 'flip_done', 'mount_link_lost', 'usb_trouble', 'engine_stalled']
  const l = digestMissed(kinds.map((k, i) => ev(k, `00:${String(i).padStart(2, '0')}`)), 0, fmt)
  expect(l).toHaveLength(kinds.length)
  const lim = limitDigest(l)
  expect(lim.shown).toHaveLength(DIGEST_MAX)
  expect(lim.more).toBe(kinds.length - DIGEST_MAX)
  expect(lim.shown[0].severity).toBe('warn') // the serious ones are the ones kept
  expect(limitDigest(l.slice(0, 3))).toEqual({ shown: l.slice(0, 3), more: 0 })
})

test('the line never carries the raw event: only its key, counts and times', () => {
  const l = digestMissed([ev('guiding_diverged', '10:00', { target: [1, 2], recent_responses: [1, 2, 3] })], 0, fmt)
  expect(JSON.stringify(l)).not.toContain('recent_responses')
  expect(Object.keys(l[0]).sort()).toEqual(['key', 'params', 'severity'])
})
