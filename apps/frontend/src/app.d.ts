declare global {
  namespace App {
    interface Locals {
      auth: {
        authenticated: boolean;
        accessToken: string | null;
        user: import("@finance-app/shared-types").AuthUser | null;
        /** The backend couldn't check the session (429, 5xx, no answer); see #lib/server/auth.ts. */
        unavailable?: boolean;
      };
    }
  }

  interface Window {
    Plaid?: {
      create: (config: {
        token: string;
        onSuccess: (publicToken: string, metadata: unknown) => void;
        onExit?: (error: unknown, metadata: unknown) => void;
      }) => {
        open: () => void;
        destroy?: () => void;
      };
    };
  }
}

export { };
