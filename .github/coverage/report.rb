# frozen_string_literal: true

formulae = Dir["Formula/**/*.rb"].sort
abort "No formula source files found" if formulae.empty?

coverage = formulae.to_h { |path| [path, {}] }
Dir[(HOMEBREW_CACHE/"tap-formula-coverage/*.lcov").to_s].each do |report|
  counts = nil
  File.foreach(report, chomp: true) do |record|
    case record
    when "end_of_record"
      counts = nil
    when /\ASF:/
      counts = coverage.fetch(record.delete_prefix("SF:"))
    when /\ADA:(\d+),(\d+)\z/
      abort "Line data without a formula path in #{report}" unless counts

      line = Integer(Regexp.last_match(1), 10)
      hits = Integer(Regexp.last_match(2), 10)
      counts[line] = counts.fetch(line, 0) + hits
    else
      abort "Invalid data in #{report}"
    end
  end
end

missing = coverage.select { |_, counts| counts.empty? }.keys
abort "No line measurements for #{missing.join(", ")}" unless missing.empty?

File.open(ARGV.fetch(0), "w") do |report|
  coverage.each do |path, counts|
    report.puts "SF:#{path}"
    counts.sort.each { |line, hits| report.puts "DA:#{line},#{hits}" }
    report.puts "LF:#{counts.length}", "LH:#{counts.values.count(&:positive?)}", "end_of_record"
  end
end
