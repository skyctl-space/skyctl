import { currentLanguage } from '../../i18n'

/** ISO 3166-1 alpha-2 codes the radio's regulatory domain can be set to (the box checks the code itself, two capital letters). */
const CODES = 'AD AE AF AG AI AL AM AO AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GT GU GW GY HK HN HR HT HU ID IE IL IM IN IQ IS IT JE JM JO JP KE KG KH KI KM KN KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SK SL SM SN SO SR ST SV SX SZ TC TD TG TH TJ TL TM TN TO TR TT TV TW TZ UA UG US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW'.split(' ')

/** The countries with their names in the page's language, sorted by name (the name is the browser's own; the code is the fallback). */
export function countryOptions(): { code: string; name: string }[] {
  let names: Intl.DisplayNames | null = null
  try { names = new Intl.DisplayNames([currentLanguage()], { type: 'region' }) } catch { names = null }
  return CODES.map((code) => ({ code, name: (names?.of(code) ?? code) || code })).sort((a, b) => a.name.localeCompare(b.name))
}
