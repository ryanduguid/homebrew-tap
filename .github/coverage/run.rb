# frozen_string_literal: true

script = File.expand_path(__FILE__)
if File.expand_path($PROGRAM_NAME) == script
  command = ARGV.first
  abort "Expected a Homebrew install, reinstall or test command" unless %w[install reinstall test].include?(command)

  ENV["HOMEBREW_COMMAND"] = command
  exec(*HOMEBREW_RUBY_EXEC_ARGS, "-r", script, "--", (HOMEBREW_LIBRARY_PATH/"brew.rb").to_s, *ARGV)
end

require "coverage"

# Homebrew starts each formula build and test in its own Ruby process.
TracePoint.new(:line) do |trace|
  next unless defined?(HOMEBREW_RUBY_EXEC_ARGS)

  trace.disable
  args = HOMEBREW_RUBY_EXEC_ARGS
  class Object
    remove_const(:HOMEBREW_RUBY_EXEC_ARGS)
  end
  Object.const_set(:HOMEBREW_RUBY_EXEC_ARGS, [*args, "-r", script].freeze)
end.enable

Coverage.start(lines: true, eval: true)
at_exit do
  next unless defined?(HOMEBREW_TAP_DIRECTORY)

  prefix = "#{HOMEBREW_TAP_DIRECTORY}/ryanduguid/homebrew-tap/"
  records = Coverage.result.filter_map do |file, data|
    next unless file.start_with?("#{prefix}Formula/") && File.extname(file) == ".rb"

    path = file.delete_prefix(prefix)
    lines = data.fetch(:lines).each_with_index.filter_map do |count, index|
      "DA:#{index + 1},#{count}" unless count.nil?
    end
    ["SF:#{path}", *lines, "end_of_record"]
  end
  unless records.empty?
    File.write(HOMEBREW_CACHE/"tap-formula-coverage/#{Process.pid}.lcov", records.flatten.join("\n") + "\n")
  end
end
