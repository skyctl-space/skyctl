// The keys of the guided tour and the glossary. Their English stays in web/src/content/tour.json and glossary.json (the manual's generator
// and the page read the same files), and a language file holds only the translations, under these keys:
//
//   tour.intro.title            tour.choice.<id>
//   tour.level.<id>.title|goal|needs
//   tour.step.<levelId>.<stepId>.title|text|needs
//   glossary.<id>.term|short
//
// Used by the page (i18n/index.tsx) and by the check script (web/scripts/check-i18n.mjs): one derivation, so they cannot disagree.
export function contentEntries(tour, glossary) {
  const out = {}
  out['tour.intro.title'] = tour.intro.title
  for (const c of tour.intro.choices) out[`tour.choice.${c.id}`] = c.label
  for (const l of tour.levels) {
    out[`tour.level.${l.id}.title`] = l.title
    out[`tour.level.${l.id}.goal`] = l.goal
    out[`tour.level.${l.id}.needs`] = l.needs
    for (const s of l.steps) {
      out[`tour.step.${l.id}.${s.id}.title`] = s.title
      out[`tour.step.${l.id}.${s.id}.text`] = s.text
      if (s.needs) out[`tour.step.${l.id}.${s.id}.needs`] = s.needs
    }
  }
  for (const g of glossary) {
    out[`glossary.${g.id}.term`] = g.term
    out[`glossary.${g.id}.short`] = g.short
  }
  return out
}
