#!/usr/bin/env ruby
# frozen_string_literal: true

#
# Extract the spell list XML (`effect-list.xml`) into the TSV that
# `hydra-model` ships.
#
# Run from the workspace root:
#
#   ruby crates/hydra-model/tools/extract_spells.rb \
#        <effect-list.xml> \
#        crates/hydra-model/data/spells.tsv
#
# A COMMITTED tool, for the reason `extract_crit_tables.rb` records: the data
# gets re-cut whenever the source table changes, and a script nobody kept
# means the next regeneration is hand work.
#
# ## What this is
#
# The spell list XML is the spell table: 515 spells, 628 messages. That makes
# it the same shape as the crit tables, the bestiary and the armament aliases,
# and like them it ships as a data file.
#
# ## The durations are Ruby, and 40 of them are real code
#
# This is the one place the table cannot be carried over whole, so it is
# measured rather than glossed. Of 338 `<duration>` bodies:
#
#   178  a plain number
#   120  arithmetic over circle ranks, level, or Spell[n].known?
#    40  REAL RUBY
#
# The 40 include five that `reget` the scrollback and re-parse a CS/TD line to
# work out how long a spell landed for:
#
#   if (history = reget) and (history = history.reverse) and
#      (line = history.find { |l| l =~ /^The air thickens and begins to swirl/ })
#      and history[history.index(line)+2] =~ /CS: ... == \+([0-9]+)/
#   then ($1.to_i - 100)/60.0 else 0.25 end
#
# That is a scripting language embedded in a data file. Hydra does not embed
# a scripting language, and evaluating these would be exactly that.
#
# So: **the 298 that are data become data, and the 40 keep their Ruby verbatim
# in the `duration_raw` column and read as `Unknown`.** Absent is not zero -- a
# consumer asking for one of those 40 gets `None` and can say
# it does not know, rather than being handed a fabricated 0.25.
#
# The split is emitted in the header comment of the TSV so a regeneration that
# changes these counts is visible in the diff.

require 'rexml/document'

SOURCE = ARGV[0] or abort "usage: #{$PROGRAM_NAME} <effect-list.xml> <out.tsv>"
DEST   = ARGV[1] or abort "usage: #{$PROGRAM_NAME} <effect-list.xml> <out.tsv>"

# A duration body that is just a number.
PLAIN = /\A-?\d+(\.\d+)?\z/

# A body built only from numbers, arithmetic, and the three lookups the model
# can answer: a spell circle's ranks, a stat, a skill, and `Spell[n].known?`.
# Anything else -- `reget`, `Spellsong.timeleft`, a block, a regex -- is code.
SIMPLE = %r{\A[\d\s.+\-*/()]*
            (?:(?:Spell\[\d+\]\.known\?|Spells\.\w+|Stats\.\w+|Skills\.\w+|\d+(?:\.\d+)?)
               [\s?:+\-*/().]*)*\z}x

# Tabs and newlines would break the TSV; a message pattern legitimately
# contains neither, so this is a guard rather than a transformation.
def clean(text)
  return '' if text.nil?

  text.to_s.gsub(/[\t\r\n]+/, ' ').strip
end

# Separators for the packed columns.
#
# **Not `|` and not `~`.** The duration bodies are Ruby, and four of them
# contain a literal `|` inside a block parameter:
#
#   history.find { |l| l =~ /^The air thickens/ }
#
# so joining with `|` would split them mid-expression and the Rust reader
# would see fragments, classifying five as `unknown` that are not -- a
# green-looking table that only a parity test counting the kinds would catch.
# `~` is no better: it is a field separator here and appears 919 times
# in the data.
#
# ASCII US (0x1f) and RS (0x1e) exist for exactly this, and MEASURED over the
# generated file both appear zero times in any value.
UNIT = "\x1f" # between the parts of one packed value
REC  = "\x1e" # between packed values in one column

def duration_kind(body)
  return 'fixed'   if body =~ PLAIN
  return 'derived' if body =~ SIMPLE

  'unknown'
end

doc = REXML::Document.new(File.read(SOURCE))
spells = doc.elements.to_a('//spell')
abort "no <spell> elements in #{SOURCE}" if spells.empty?

counts = Hash.new(0)
rows = spells.map do |spell|
  durations = spell.elements.to_a('duration').map do |d|
    body = clean(d.text)
    kind = duration_kind(body)
    counts[kind] += 1
    # cast-type is absent on most: a spell with one duration does not say
    # which form it is, and an absent cast-type means :self.
    [d.attributes['cast-type'] || 'self', kind, body].join(UNIT)
  end

  costs = spell.elements.to_a('cost').to_h { |c| [c.attributes['type'], clean(c.text)] }
  bonuses = spell.elements.to_a('bonus').map { |b| "#{b.attributes['type']}#{UNIT}#{clean(b.text)}" }
  messages = spell.elements.to_a('message').to_h { |m| [m.attributes['type'], clean(m.text)] }
  cooldowns = spell.elements.to_a('cooldown').to_h { |c| [c.attributes['type'], clean(c.text)] }

  [
    spell.attributes['number'],
    clean(spell.attributes['name']),
    spell.attributes['type'],
    spell.attributes['availability'],
    costs['mana'], costs['spirit'], costs['stamina'], costs['renew'],
    durations.join(REC),
    bonuses.join(REC),
    messages['start'],
    messages['end'],
    messages['target-start'],
    cooldowns['group'],
    cooldowns['target'],
  ].map { |v| v.nil? ? '' : v.to_s }
end

HEADER = %w[
  number name type availability
  mana_cost spirit_cost stamina_cost renew_cost
  durations bonuses
  msg_start msg_end msg_target_start
  cooldown_group cooldown_target
].freeze

File.open(DEST, 'w') do |out|
  out.puts "# Generated by tools/extract_spells.rb from the spell list XML (effect-list.xml)."
  out.puts '# Do not hand-edit: re-run the tool.'
  # WHICH COPY, and this is not bookkeeping. Copies of effect-list.xml from
  # before the cooldown feature have no `<cooldown>` elements at all. Cutting
  # from one would produce a table where `with_cooldowns()` is empty and the
  # invariant test passes VACUOUSLY over zero rows -- a green suite reporting
  # a feature that is not there. These lines record which file was read and
  # how many cooldowns it held, so a stale copy shows up in the diff.
  out.puts "# source\t#{File.expand_path(SOURCE)}"
  out.puts "# source-mtime\t#{File.mtime(SOURCE).strftime('%Y-%m-%d %H:%M:%S')}"
  out.puts "# spells\t#{rows.length}"
  out.puts "# cooldowns\t#{rows.count { |r| !r[13].empty? || !r[14].empty? }}"
  # The duration split, in the file, so a regeneration that changes it shows up
  # in the diff rather than being absorbed silently.
  out.puts "# durations\tfixed=#{counts['fixed']}\tderived=#{counts['derived']}\tunknown=#{counts['unknown']}"
  out.puts HEADER.join("\t")
  rows.each { |r| out.puts r.join("\t") }
end

warn "wrote #{rows.length} spells to #{DEST}"
warn "durations: fixed=#{counts['fixed']} derived=#{counts['derived']} unknown=#{counts['unknown']}"
