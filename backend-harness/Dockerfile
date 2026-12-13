FROM ruby:3.4-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
    libimlib2-dev libmagic-dev libwebp-dev libpq-dev imagemagick file \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=upstream Gemfile Gemfile.lock ./
RUN gem install bundler -v "$(awk '/^BUNDLED WITH/ { getline; print $1 }' Gemfile.lock)" \
 && bundle install -j"$(nproc)"
COPY --from=upstream . .
# Baked in, not bind-mounted: a mount's source is the checkout's path, so
# every worktree would see a different `app` config and recreate the shared
# container under another worktree's run.
COPY config.yml.ci /app/config.yml.ci
COPY seed.rb /harness/seed.rb
