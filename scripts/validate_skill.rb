#!/usr/bin/env ruby
# Validate the repository's Agent Skill frontmatter and local Markdown links
# using Ruby's standard-library YAML parser; no npm or Ruby gems are required.

require "pathname"
require "yaml"

def fail_validation(message)
  warn "Agent Skill validation failed: #{message}"
  exit 1
end

skill_dir = Pathname(ARGV.fetch(0) { fail_validation("pass a skill directory") }).expand_path
skill_root = skill_dir.realpath
skill_file = skill_dir.join("SKILL.md")
fail_validation("#{skill_file} is missing") unless skill_file.file?

document = skill_file.read
match = document.match(/\A---\s*\n(.*?)\n---\s*(?:\n|\z)/m)
fail_validation("SKILL.md must start with YAML frontmatter") unless match

begin
  metadata = YAML.safe_load(match[1], permitted_classes: [], permitted_symbols: [], aliases: false)
rescue Psych::Exception => error
  fail_validation("invalid frontmatter YAML (#{error.class})")
end

fail_validation("frontmatter must be a mapping") unless metadata.is_a?(Hash)
allowed_keys = %w[name description license compatibility metadata]
unknown_keys = metadata.keys.map(&:to_s) - allowed_keys
fail_validation("unsupported frontmatter keys: #{unknown_keys.join(', ')}") unless unknown_keys.empty?

name = metadata["name"]
description = metadata["description"]
fail_validation("name must match the skill directory") unless name == skill_dir.basename.to_s
unless name.is_a?(String) && name.bytesize <= 64 && name.match?(/\A[a-z0-9]+(?:-[a-z0-9]+)*\z/)
  fail_validation("name must be 1-64 lowercase letters, digits, or single hyphen-separated segments")
end
unless description.is_a?(String) && !description.strip.empty? && description.length <= 1024
  fail_validation("description must be a nonempty string of at most 1024 characters")
end
%w[license compatibility].each do |key|
  value = metadata[key]
  fail_validation("#{key} must be a string") if value && !value.is_a?(String)
end
if metadata["compatibility"] && metadata["compatibility"].length > 500
  fail_validation("compatibility must be at most 500 characters")
end
if metadata.key?("metadata") && !metadata["metadata"].is_a?(Hash)
  fail_validation("metadata must be a mapping")
end
if metadata["metadata"] && !metadata["metadata"].all? { |key, value| key.is_a?(String) && value.is_a?(String) }
  fail_validation("metadata keys and values must be strings")
end

links = document.scan(/\[[^\]]*\]\(([^)]+)\)/).flatten
links.each do |link|
  target = link.split(/[?#]/, 2).first
  next if target.empty? || target.match?(/\A[a-z][a-z0-9+.-]*:/i)

  resolved = skill_dir.join(target).cleanpath
  begin
    real_target = resolved.realpath
  rescue Errno::ENOENT
    fail_validation("local Markdown link does not resolve: #{target}")
  end
  unless real_target.to_s.start_with?(skill_root.to_s + File::SEPARATOR) && real_target.file?
    fail_validation("local Markdown link does not resolve inside the skill: #{target}")
  end
end

puts "Agent Skill valid: #{name}"
