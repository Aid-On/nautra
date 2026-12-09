// SPDX-License-Identifier: Apache-2.0

// wordfreq prints the most frequent words of the text on stdin.
//
//	GOOS=wasip1 GOARCH=wasm go build -o wordfreq.wasm .
//	nautra run -i wordfreq.wasm 5 < README.md
//
// It is a filter: it needs stdin and nothing else, so the run line gives it
// -i and nothing else.
package main

import (
	"bufio"
	"fmt"
	"os"
	"sort"
	"strconv"
	"strings"
	"unicode"
)

func main() {
	top := 10
	if len(os.Args) > 1 {
		n, err := strconv.Atoi(os.Args[1])
		if err != nil || n < 1 {
			fmt.Fprintln(os.Stderr, "usage: wordfreq [HOW-MANY] < TEXT")
			os.Exit(2)
		}
		top = n
	}

	counts := map[string]int{}
	words := bufio.NewScanner(os.Stdin)
	words.Buffer(make([]byte, 64*1024), 1024*1024)
	words.Split(bufio.ScanWords)
	for words.Scan() {
		word := strings.ToLower(strings.TrimFunc(words.Text(), func(r rune) bool {
			return !unicode.IsLetter(r) && !unicode.IsDigit(r)
		}))
		if word != "" {
			counts[word]++
		}
	}
	if err := words.Err(); err != nil {
		fmt.Fprintln(os.Stderr, "wordfreq:", err)
		os.Exit(1)
	}
	if len(counts) == 0 {
		// Without -i a workload's stdin is closed, which reads as no text.
		fmt.Fprintln(os.Stderr, "wordfreq: no text on stdin (a run reads stdin only with -i)")
		os.Exit(1)
	}

	found := make([]string, 0, len(counts))
	for word := range counts {
		found = append(found, word)
	}
	sort.Slice(found, func(a, b int) bool {
		if counts[found[a]] != counts[found[b]] {
			return counts[found[a]] > counts[found[b]]
		}
		return found[a] < found[b]
	})
	if len(found) > top {
		found = found[:top]
	}
	for _, word := range found {
		fmt.Printf("%6d  %s\n", counts[word], word)
	}
}
