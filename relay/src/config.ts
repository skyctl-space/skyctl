// The one place that names the domain. box.skyctl.space is a placeholder for the delegated subdomain the owner chooses (ADR 0085, O1);
// the Worker reads the real value from the BOX_ZONE variable.
export const DEFAULT_BOX_ZONE = "box.skyctl.space";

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
  aTtl: 120,
  txtTtl: 60,
};
