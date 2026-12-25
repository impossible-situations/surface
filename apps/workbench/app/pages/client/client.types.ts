export type Client = {
  name: string;
  public: boolean;
  auth: Auth;
  grants: string[];
  id_token_on_refresh: boolean;
  rules: Rule[];
  error: string;
};
export type Auth = "client_secret_basic" | "private_key_jwt";
export type Rule = {
  id: string;
  claim: string;
  kind: Source;
  value: string;
  from: string;
  pairs: Pair[];
};
export type Source = "const" | "from" | "from_map";
export type Pair = {
  id: string;
  key: string;
  value: string;
};
