// The stylesheet half of the UI shell contract's I.4, as warnings. The shell owns the layers and the fixed slots, so it is exempt.
export default {
  defaultSeverity: 'warning',
  rules: {
    'declaration-property-value-disallowed-list': [
      { 'z-index': ['/^-?\\d+$/'], position: ['fixed'], '/^(height|min-height|max-height)$/': ['/100vh/'], 'font-size': ['/^([0-9]|1[01])(\\.\\d+)?px$/'] },
      { message: (property, value) => `${property}: ${value} (use a --z-* token, 100dvh, a shell slot, or text of 12 px and more)` },
    ],
  },
  overrides: [{ files: ['src/shell/**/*.css'], rules: { 'declaration-property-value-disallowed-list': null } }],
}
