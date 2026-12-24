import type { Client } from "./client.types.ts";

export const publicChanged = (draft: Client) => {
  if (draft.public) draft.grants = draft.grants.filter((grant) => grant !== "client_credentials");
};
