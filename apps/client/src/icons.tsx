import type { ReactNode } from "react";

const shapes = {
  search: <><circle cx="7" cy="7" r="4.5" /><path d="M10.5 10.500 14 14" /></>,
  hosts: <><rect x="2" y="2.500" width="12" height="4.500" rx="1.200" /><rect x="2" y="9" width="12" height="4.500" rx="1.200" /><path d="M4.600 4.750h.01M4.600 11.250h.01" /></>,
  cloud: <path d="M4.500 12.500a2.900 2.900 0 0 1-.3-5.800 4 4 0 0 1 7.700-.6 3.200 3.200 0 0 1-.2 6.400z" />,
  server: <><rect x="2.500" y="3" width="11" height="10" rx="1.500" /><path d="M2.500 8h11M5 5.500h.01M5 10.500h.01" /></>,
  proxy: <><path d="M2 8h3M11 8h3" /><rect x="5" y="4.500" width="6" height="7" rx="1.500" /></>,
  device: <><rect x="2" y="3" width="12" height="8" rx="1.300" /><path d="M5.500 13.500h5" /></>,
  plus: <path d="M8 3v10M3 8h10" />,
  close: <path d="m4 4 8 8M12 4l-8 8" />,
  alert: <path d="M8 2.500 14 13H2zM8 6.500v3M8 11.300h.01" />,
  terminal: <path d="m3 4 4 4-4 4M8.500 12H13" />,
  snippet: <><rect x="2.500" y="2.500" width="11" height="11" rx="1.500" /><path d="m5 6 2 2-2 2M8.500 10H11" /></>,
  up: <path d="M8 13V3M4 7l4-4 4 4" />,
  split: <><rect x="2.500" y="3" width="11" height="10" rx="1.500" /><path d="M8 3v10" /></>,
  grip: <path d="M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01" strokeWidth={2.2} />,
  folder: <path d="M2 4.500A1.500 1.500 0 0 1 3.500 3h2.800l1.400 1.600h4.800A1.500 1.500 0 0 1 14 6.100v5.400a1.500 1.500 0 0 1-1.500 1.500h-9A1.500 1.500 0 0 1 2 11.500z" />,
  file: <><path d="M4 2.500h5l3 3v8H4z" /><path d="M9 2.500v3h3" /></>,
  download: <path d="M8 2.500v8M4.500 7.500 8 11l3.500-3.500M3 13.500h10" />,
  upload: <path d="M8 11V3M4.500 6.500 8 3l3.500 3.500M3 13.500h10" />,
  refresh: <path d="M13 8a5 5 0 1 1-1.500-3.600M13 2.500V5h-2.500" />,
  rename: <path d="M3 13h3l7-7-3-3-7 7zM9 4l3 3" />,
  trash: <path d="M3 4.500h10M6.500 4.500V3h3v1.500M4.500 4.500l.600 9h5.800l.600-9" />,
  down: <path d="M8 3v10M4 9l4 4 4-4" />,
};
export type IconName = keyof typeof shapes;

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
      {shapes[name]}
    </svg>
  );
}

export function Bird({ size }: { size: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
      <path d="M50 21 60 30 50 39" fill="none" stroke="var(--breast)" strokeWidth="6" strokeLinecap="round" strokeLinejoin="round" />
      <path d="M6 44 30.500 18.200A14 14 0 1 1 38 44Z" fill="var(--wing)" />
      <circle cx="41" cy="27" r="2.800" fill="var(--night)" />
      <rect x="20" y="50" width="30" height="6" rx="3" fill="var(--mist)" />
    </svg>
  );
}

export function IconButton({ icon, label, onClick }: { icon: IconName; label: string; onClick: () => void }) {
  return (
    <button type="button" className="icon-button" aria-label={label} title={label} onClick={onClick}>
      <Icon name={icon} />
    </button>
  );
}

export function Keys({ children }: { children: ReactNode }) {
  return <kbd>{children}</kbd>;
}
