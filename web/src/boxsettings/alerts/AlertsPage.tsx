import { useCallback, useEffect, useRef, useState } from 'react'
import { copyText } from '../../clipboard'
import { Disclosure, Field, Switch } from '../../components/ui'
import { t } from '../../i18n'
import { QrBlock } from '../remote/RemotePage'
import type { Ctx } from '../registry'
import { getNotify, putNotify, testNotify, type NotifyInfo, type NotifyResult } from './api'
import { rememberAlerts } from './section'

/**
 * Settings > Alerts: when a run needs you, the box sends ONE alert to your phone at once and ONE more after 10 minutes if nobody has read it, and
 * nothing after that (owner, 2026-12-21). The push service is ntfy; the topic the box made is the secret and is shown here, to an Admin, as a text to
 * copy and as a QR code for the app. The access token (for a protected server) is write-only: the box never sends it back.
 */
export function AlertsPage({ c }: { c: Ctx }) {
  const admin = c.role === 'admin'
  const [info, setInfo] = useState<NotifyInfo | null>(null)
  const [denied, setDenied] = useState(false)
  const [busy, setBusy] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [server, setServer] = useState<string | null>(null)
  const [token, setToken] = useState('')
  const [copied, setCopied] = useState(false)
  const [testResult, setTestResult] = useState<'ok' | 'failed' | null>(null)
  const [askNew, setAskNew] = useState(false)
  const alive = useRef(true)
  const host = useRef<HTMLDivElement>(null)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const load = useCallback(async () => {
    try {
      const r = await getNotify()
      if (!alive.current) return
      if (r.status === 401 || r.status === 403) { setDenied(true); return }
      if (!r.info) return
      setDenied(false)
      setInfo(r.info)
      rememberAlerts(r.info)
    } catch { /* the box did not answer: the next look tries again */ }
  }, [])
  useEffect(() => {
    if (!admin) return
    void load()
    const id = window.setInterval(() => { void load() }, 10000)
    return () => window.clearInterval(id)
  }, [load, admin])

  const act = async (name: string, f: () => Promise<NotifyResult>, after?: (r: NotifyResult) => void) => {
    setBusy(name); setErr(null)
    const r = await f()
    if (!alive.current) return
    setBusy(null)
    if (!r.ok) setErr(r.status === 0 ? t('alerts.no_answer') : r.message ?? t('alerts.no_answer'))
    else { if (r.info) { setInfo(r.info); rememberAlerts(r.info) } after?.(r) }
    return r
  }

  if (!admin || denied) {
    return (
      <div data-testid="alerts-page" data-state="admin-only">
        <p className="hint-text">{t('alerts.intro')}</p>
        <p className="hint-text gate-why" role="note" data-testid="alerts-admin-only">{t('alerts.admin_only')}</p>
      </div>
    )
  }
  if (!info) return <div data-testid="alerts-page" data-state="loading"><p className="hint-text" role="status">{t('alerts.loading')}</p></div>

  const serverText = server ?? info.server
  const serverDirty = serverText.trim() !== info.server
  const qrText = info.app_url ?? info.subscribe_url
  const doTest = async () => {
    setTestResult(null)
    const r = await act('test', testNotify)
    if (r) setTestResult(r.ok ? 'ok' : 'failed')
    await load()
  }

  return (
    <div data-testid="alerts-page" data-state={info.enabled ? 'on' : 'off'} ref={host}>
      <p className="hint-text">{t('alerts.intro')}</p>
      {err && <p className="field-err" role="alert" data-testid="alerts-error">{err}</p>}
      {info.sim && <p className="hint-text" role="note" data-testid="alerts-sim">{t('alerts.sim')}</p>}

      <Switch checked={info.enabled} disabled={busy != null} label={t('alerts.enable')} hint={t('alerts.enable_hint')}
        onChange={(enabled) => void act('enable', () => putNotify({ enabled }))} />

      <section aria-labelledby="alerts-when-h" data-testid="alerts-when">
        <h2 className="subhead" id="alerts-when-h">{t('alerts.when_title')}</h2>
        <ul className="alerts-list">
          <li>{t('alerts.when_resume')}</li>
          <li>{t('alerts.when_refused')}</li>
          <li>{t('alerts.when_flip')}</li>
          <li>{t('alerts.when_failed')}</li>
          <li>{t('alerts.when_mount')}</li>
        </ul>
        <p className="hint-text" data-testid="alerts-rule">{t('alerts.rule', { minutes: info.repeat_after_minutes })}</p>
      </section>

      <section aria-labelledby="alerts-phone-h" data-testid="alerts-phone">
        <h2 className="subhead" id="alerts-phone-h">{t('alerts.phone_title')}</h2>
        <ol className="alerts-list">
          <li>{t('alerts.step_install')}</li>
          <li>{t('alerts.step_subscribe')}</li>
          <li>{t('alerts.step_test')}</li>
        </ol>
        <Field label={t('alerts.topic')} hint={t('alerts.topic_hint')}>
          {(id) => (
            <div className="btnrow">
              <input id={id} type="text" readOnly value={info.topic} data-testid="alerts-topic" onFocus={(e) => e.currentTarget.select()} />
              <button type="button" data-testid="alerts-copy" onClick={() => { void copyText(info.topic, host.current ?? document.body).then((ok) => setCopied(ok)) }}>{copied ? t('alerts.copied') : t('alerts.copy')}</button>
            </div>
          )}
        </Field>
        <QrBlock text={qrText} label={t('alerts.qr_label')} id="alerts" />
        <p className="hint-text"><a href={info.subscribe_url} target="_blank" rel="noreferrer noopener" data-testid="alerts-link">{t('alerts.open_link')}</a></p>
        <div className="btnrow">
          {!askNew
            ? <button type="button" data-testid="alerts-new-topic" disabled={busy != null} onClick={() => setAskNew(true)}>{t('alerts.new_topic')}</button>
            : (
              <>
                <p className="hint-text" role="note">{t('alerts.new_topic_ask')}</p>
                <button type="button" className="primary" data-testid="alerts-new-topic-yes" disabled={busy != null} onClick={() => void act('topic', () => putNotify({ new_topic: true }), () => { setAskNew(false); setCopied(false) })}>{t('alerts.new_topic_yes')}</button>
                <button type="button" data-testid="alerts-new-topic-no" onClick={() => setAskNew(false)}>{t('alerts.cancel')}</button>
              </>
            )}
        </div>
      </section>

      <section aria-labelledby="alerts-test-h" data-testid="alerts-test">
        <h2 className="subhead" id="alerts-test-h">{t('alerts.test_title')}</h2>
        <div className="btnrow">
          <button type="button" className="primary" data-testid="alerts-send-test" disabled={busy != null} onClick={() => void doTest()}>{t('alerts.send_test')}</button>
        </div>
        {testResult === 'ok' && <p className="hint-text" role="status" data-testid="alerts-test-ok">{t('alerts.test_ok')}</p>}
        {testResult === 'failed' && <p className="hint-text gate-why" role="status" data-testid="alerts-test-failed">{t('alerts.test_failed')}</p>}
        {info.last && !info.last.ok && testResult == null && <p className="hint-text gate-why" role="status" data-testid="alerts-last-failed">{t('alerts.last_failed')}</p>}
      </section>

      <Disclosure title={t('alerts.server_title')} summary={info.server === info.default_server ? t('alerts.server_default') : info.server}>
        <Field label={t('alerts.server')} hint={t('alerts.server_hint')}>
          {(id) => <input id={id} type="url" inputMode="url" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={serverText} data-testid="alerts-server" onChange={(e) => setServer(e.target.value)} />}
        </Field>
        <div className="btnrow">
          <button type="button" data-testid="alerts-server-save" disabled={busy != null || !serverDirty} onClick={() => void act('server', () => putNotify({ server: serverText.trim() }), () => setServer(null))}>{t('alerts.save')}</button>
          {info.server !== info.default_server && <button type="button" data-testid="alerts-server-default" disabled={busy != null} onClick={() => void act('server', () => putNotify({ server: info.default_server }), () => setServer(null))}>{t('alerts.use_default')}</button>}
        </div>
        <Field label={t('alerts.token')} hint={info.token_set ? t('alerts.token_is_set') : t('alerts.token_hint')}>
          {(id) => <input id={id} type="password" autoComplete="off" autoCapitalize="none" spellCheck={false} value={token} data-testid="alerts-token" onChange={(e) => setToken(e.target.value)} />}
        </Field>
        <div className="btnrow">
          <button type="button" data-testid="alerts-token-save" disabled={busy != null || token.trim() === ''} onClick={() => void act('token', () => putNotify({ token: token.trim() }), () => setToken(''))}>{t('alerts.save')}</button>
          {info.token_set && <button type="button" data-testid="alerts-token-clear" disabled={busy != null} onClick={() => void act('token', () => putNotify({ token: null }), () => setToken(''))}>{t('alerts.token_clear')}</button>}
        </div>
      </Disclosure>

      <p className="hint-text" role="note" data-testid="alerts-privacy">{t('alerts.privacy')}</p>
    </div>
  )
}
