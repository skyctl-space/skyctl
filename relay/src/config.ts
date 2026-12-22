// The one place that names the domain: skyctl.link, a registered root domain with its own Cloudflare zone (ADR 0085, addendum of 2026-12-21).
// The Worker reads the real value from the BOX_ZONE variable.
export const DEFAULT_BOX_ZONE = "skyctl.link";

/** Labels in the zone that are never a box: the relay's own host and the usual service names. A box label is a random id (see names.ts), and every
 * label that is not an id, or that starts with an underscore, is reserved too. */
export const RESERVED_LABELS: readonly string[] = ["relay", "www", "api", "mail", "_psl", "_acme-challenge", "_dmarc"];

export interface Limits {
  /** Largest request body in bytes. */
  maxBody: number;
  /** Accepted clock difference between box and relay, seconds. */
  skewSeconds: number;
  /** How long a nonce is remembered, seconds (more than twice the skew). */
  nonceTtl: number;
  /** Registrations per source address per hour, and for the whole relay per hour. */
  registerPerIpPerHour: number;
  registerGlobalPerHour: number;
  /** Signed calls per box per hour. */
  perBoxPerHour: number;
  /** A TXT record lives this long (seconds) before the sweep removes it. */
  challengeTtl: number;
  /** At most this many TXT values per box. */
  maxTxt: number;
  /** A box with no signed call for this long (seconds) is removed by the scheduled clean-up. */
  staleAfter: number;
  /** TTLs of the published records. */
  aTtl: number;
  txtTtl: number;
}

export const DEFAULT_LIMITS: Limits = {
  maxBody: 1024,
  skewSeconds: 300,
  nonceTtl: 660,
  registerPerIpPerHour: 5,
  registerGlobalPerHour: 200,
  perBoxPerHour: 60,
  challengeTtl: 600,
  maxTxt: 2,
  staleAfter: 120 * 86400,
  aTtl: 120,
  txtTtl: 60,
};
