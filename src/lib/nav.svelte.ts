export const ROUTES = ["accounts", "dashboard", "servers", "automation", "settings"] as const;
export type Route = (typeof ROUTES)[number];

export const nav: { route: Route } = $state({ route: "accounts" });
