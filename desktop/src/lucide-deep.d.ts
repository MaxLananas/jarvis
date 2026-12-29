// Deep per-icon imports from lucide-react (fast builds): lucide ships no
// per-icon .d.ts, so declare every deep icon module as a LucideIcon.
declare module 'lucide-react/dist/esm/icons/*.js' {
  import type { LucideIcon } from 'lucide-react';
  const Icon: LucideIcon;
  export default Icon;
}
