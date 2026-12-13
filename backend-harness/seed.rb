# Creates one seed site through the real Site model and prints it as JSON.
# Usage: bundle exec ruby /harness/seed.rb [--supporter] [--stale]
require 'json'
require 'securerandom'
require './environment'

DB.loggers.clear
Site.bcrypt_cost = BCrypt::Engine::MIN_COST

name = "lt-#{SecureRandom.hex(4)}"
password = "pw-#{name}"
site = Site.new(username: name, password: password, email: "#{name}@example.com",
                email_confirmed: true)
site.save_changes(validate: true)
site.update(plan_type: 'supporter') if ARGV.include?('--supporter')
updated_at = ARGV.include?('--stale') ? Time.now - (201 * 86_400) : Time.now
site.update(site_updated_at: updated_at)
site.generate_api_key!
puts JSON.generate(username: name, password: password, api_key: site.reload.api_key)
