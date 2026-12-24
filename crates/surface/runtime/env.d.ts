interface TrustedTypePolicyFactory {
  createPolicy(name: string, rules: { createHTML: (html: string) => string }): { createHTML: (html: string) => string };
}

interface Window {
  readonly trustedTypes?: TrustedTypePolicyFactory;
}

interface Document {
  ariaNotify?: (message: string, options?: { priority?: "normal" | "high" }) => void;
}
