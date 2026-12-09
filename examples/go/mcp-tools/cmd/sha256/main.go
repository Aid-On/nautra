// SPDX-License-Identifier: Apache-2.0

// sha256 is a tool: the SHA-256 digest of a text, in hexadecimal.
//
//	echo '{"text": "tide"}' | nautra run -i sha256.wasm
//
// It is given nothing: it can only compute.
package main

import (
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"os"
)

func main() {
	var asked struct {
		Text string `json:"text"`
	}
	if err := json.NewDecoder(os.Stdin).Decode(&asked); err != nil {
		fmt.Fprintln(os.Stderr, "the arguments are not JSON:", err)
		os.Exit(1)
	}
	fmt.Printf("%x\n", sha256.Sum256([]byte(asked.Text)))
}
