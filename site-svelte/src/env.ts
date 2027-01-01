import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
  PUBLIC_MEERKAT_VERSION: {
    public: true,
    static: true,
  },
});
