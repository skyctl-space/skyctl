// The UI shell contract's "no raw network, storage or dialog" rule (I.4), as warnings while the existing code is moved behind the client and the device store.
import tseslint from 'typescript-eslint'

const raw = (name, why) => ({ name, message: why })
export default [
  {
    files: ['src/**/*.{ts,tsx}'],
    ignores: ['src/api.ts'],
    languageOptions: { parser: tseslint.parser },
    linterOptions: { reportUnusedDisableDirectives: 'off' },
    // the code has comments that switch this rule off; it is not installed, so it is named here and does nothing
    plugins: { 'react-hooks': { rules: { 'exhaustive-deps': { create: () => ({}) } } } },
    rules: {
      'no-restricted-globals': ['warn',
        ...['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource'].map((n) => raw(n, 'reach the box through the client (api.ts)')),
        ...['confirm', 'alert', 'prompt'].map((n) => raw(n, 'confirm in place (.confirm), never a native dialog')),
        raw('localStorage', 'keep device settings in useDeviceSetting')],
      'no-restricted-syntax': ['warn',
        { selector: 'Literal[value=/^\\/(api|files|stream|snapshot)([\\/?.]|$)/]', message: 'box addresses belong to the client (api.ts)' },
        { selector: 'TemplateElement[value.raw=/^\\/(api|files|stream|snapshot)([\\/?.]|$)/]', message: 'box addresses belong to the client (api.ts)' }],
    },
  },
]
