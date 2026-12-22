import type { Host, Stop } from "./api";
import { Icon, type IconName } from "./icons";

export interface Hop {
  name: string;
  icon: IconName;
  /** Runs through someone else's network, so it is drawn in orange. */
  outside: boolean;
}

function hop(stop: Stop, hosts: Host[]): Hop {
  switch (stop.type) {
    case "jump":
      return { name: hosts.find((h) => h.id === stop.hostId)?.name ?? "Deleted host", icon: "server", outside: false };
    case "cloudflare":
      return { name: "Cloudflare", icon: "cloud", outside: true };
    case "socks5":
      return { name: "SOCKS5 proxy", icon: "proxy", outside: true };
    case "httpProxy":
      return { name: "HTTP proxy", icon: "proxy", outside: true };
  }
}

/** Every stop on the way, ending with the server itself. */
export function hops(host: Host, hosts: Host[]): Hop[] {
  return [...host.route.map((s) => hop(s, hosts)), { name: host.name, icon: "server", outside: false }];
}

export function via(host: Host, hosts: Host[]) {
  const names = hops(host, hosts).slice(0, -1).map((h) => h.name);
  return names.length ? names.join(", ") : "Direct";
}

/** The small drawing of a route in a list row. */
export function RouteLine({ host, hosts, failed }: { host: Host; hosts: Host[]; failed: boolean }) {
  const all = hops(host, hosts);
  return (
    <span className="route-line" aria-hidden="true">
      <i className="end" />
      {all.slice(0, -1).map((h, i) => (
        <span key={i} className={h.outside ? "outside" : "own"}>
          <i className="line" />
          <i className="stop"><Icon name={h.icon} size={12} /></i>
        </span>
      ))}
      <span className={failed ? "failed" : "own"}><i className="line" /><i className="end" /></span>
    </span>
  );
}
