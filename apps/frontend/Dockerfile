# Frontend image: the SvelteKit app built with adapter-node.
# Build from the repository root (it needs packages/shared-types):
#   docker build -f apps/frontend/Dockerfile -t runway-frontend .
# Configured at run time: PUBLIC_API_BASE_URL (the API's public address) and ORIGIN (this site's).

FROM node:24-alpine AS build
WORKDIR /repo
COPY packages/shared-types packages/shared-types
COPY apps/frontend/package.json apps/frontend/package-lock.json apps/frontend/
RUN cd apps/frontend && npm ci
COPY apps/frontend apps/frontend
RUN cd apps/frontend && npm run build && npm prune --omit=dev

FROM node:24-alpine
WORKDIR /app
ENV NODE_ENV=production \
    PORT=3000
COPY --from=build /repo/apps/frontend/package.json ./
COPY --from=build /repo/apps/frontend/node_modules ./node_modules
COPY --from=build /repo/apps/frontend/build ./build
USER node
EXPOSE 3000
CMD ["node", "build"]
