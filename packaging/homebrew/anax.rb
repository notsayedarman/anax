# typed: strict
# frozen_string_literal: true

# Homebrew formula template.
# The repository is private, so the URL needs access; pin the real sha256 when
# a tarball is published. Test: ruby -c anax.rb
class Anax < Formula
  desc "Local, memory-centric AI runtime"
  homepage "https://github.com/notsayedarman/anax"
  url "https://github.com/notsayedarman/anax/archive/refs/tags/anax-v0.3.0.tar.gz"
  sha256 :no_check # template: replace with the tarball hash once published
  license "Apache-2.0"
  head "https://github.com/notsayedarman/anax.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "crates/anax-cli")
    generate_completions_from_executable(bin/"anax", "completions")
  end

  test do
    assert_match "anax", shell_output("#{bin}/anax --version")
  end
end
