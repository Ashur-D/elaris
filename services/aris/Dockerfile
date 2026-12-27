FROM node:24-bookworm-slim
WORKDIR /app/services/aris
COPY services/aris/package*.json ./
RUN npm ci --omit=dev --ignore-scripts
COPY services/aris/*.mjs ./
COPY services/feedback/*.mjs ../feedback/
COPY README.md /app/
COPY docs/*.md /app/docs/
USER node
CMD ["node", "index.mjs"]
