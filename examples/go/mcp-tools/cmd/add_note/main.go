// SPDX-License-Identifier: Apache-2.0

// add_note is a tool: it adds one line to /notes/notes.md and says how many
// notes there are now.
//
//	echo '{"text": "high water at Hakodate is 04:12"}' |
//	  nautra run -i -v ./notes:/notes add_note.wasm
//
// It is the only tool of the three that may write, and /notes is all it may
// write to.
package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"strings"
)

const file = "/notes/notes.md"

func main() {
	var asked struct {
		Text string `json:"text"`
	}
	if err := json.NewDecoder(os.Stdin).Decode(&asked); err != nil {
		fail(fmt.Errorf("the arguments are not JSON: %w", err))
	}
	text := strings.Join(strings.Fields(asked.Text), " ")
	if text == "" {
		fail(fmt.Errorf("the note is empty"))
	}

	notes, err := os.OpenFile(file, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o644)
	if err != nil {
		fail(err)
	}
	if _, err := fmt.Fprintf(notes, "- %s\n", text); err != nil {
		fail(err)
	}
	if err := notes.Close(); err != nil {
		fail(err)
	}

	all, err := os.ReadFile(file)
	if err != nil {
		fail(err)
	}
	fmt.Printf("noted; %d in all\n", bytes.Count(all, []byte("\n")))
}

func fail(err error) {
	fmt.Fprintln(os.Stderr, err)
	os.Exit(1)
}
