export type Ship = {
  placement: Placement;
  reason: string;
  scheduled: boolean;
  at: string;
  zone: string;
  builds: Build[];
  error: string;
};
export type Placement = "test" | "live_north" | "live_south";
export type Build = {
  id: string;
  service: string;
  version: string;
  change: string;
  config: boolean;
};
