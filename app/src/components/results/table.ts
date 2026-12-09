/**
 * Dense result tables (MD3 has no data table spec; built from Antigravity
 * tokens): header in --on-surface-variant, rows divided by --outline-variant,
 * values in Google Sans Code.
 */
export const tbl = {
  table: 'w-full border-collapse text-sm',
  th: 'sticky top-0 z-[1] border-b border-outline-variant bg-surface px-4 py-3 text-left text-xs font-medium whitespace-nowrap text-on-surface-variant',
  td: 'border-b border-outline-variant px-4 py-2.5 align-top font-mono text-[0.84375rem] tabular',
  row: 'transition-colors duration-150 ease-out-quad last:[&>td]:border-b-0 hover:bg-state-hover',
  card: 'flex flex-col gap-1.5 border-b border-outline-variant px-4 py-3.5 last:border-b-0',
}

export const MAX_ROWS = 2000
