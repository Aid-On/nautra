// SPDX-License-Identifier: Apache-2.0

// csv_rows is a tool: the rows of a CSV file under /data, as JSON objects,
// optionally only those where the named columns have the given values.
//
//	echo '{"file": "tides.csv", "where": {"port": "Hakodate"}}' |
//	  nautra run -i -v ./data:/data:ro csv_rows.wasm
//
// A tool reads its arguments as JSON on stdin and writes its result on
// stdout. This one is given /data to read and nothing else.
package main

import (
	"encoding/csv"
	"encoding/json"
	"fmt"
	"os"
	"path"
)

type arguments struct {
	File  string            `json:"file"`
	Where map[string]string `json:"where"`
	Limit int               `json:"limit"`
}

func main() {
	var asked arguments
	if err := json.NewDecoder(os.Stdin).Decode(&asked); err != nil {
		fail(fmt.Errorf("the arguments are not JSON: %w", err))
	}
	if asked.Limit <= 0 {
		asked.Limit = 100
	}

	file, err := os.Open(path.Join("/data", asked.File))
	if err != nil {
		fail(err)
	}
	defer file.Close()
	table, err := csv.NewReader(file).ReadAll()
	if err != nil {
		fail(fmt.Errorf("%s: %w", asked.File, err))
	}
	if len(table) == 0 {
		fail(fmt.Errorf("%s is empty", asked.File))
	}

	columns := table[0]
	at := map[string]int{}
	for i, name := range columns {
		at[name] = i
	}
	for name := range asked.Where {
		if _, known := at[name]; !known {
			fail(fmt.Errorf("%s has no column '%s': its columns are %v", asked.File, name, columns))
		}
	}

	rows := []map[string]string{}
	for _, line := range table[1:] {
		if len(rows) == asked.Limit {
			break
		}
		keep := true
		for name, value := range asked.Where {
			keep = keep && at[name] < len(line) && line[at[name]] == value
		}
		if !keep {
			continue
		}
		row := map[string]string{}
		for i, name := range columns {
			if i < len(line) {
				row[name] = line[i]
			}
		}
		rows = append(rows, row)
	}
	json.NewEncoder(os.Stdout).Encode(rows)
}

func fail(err error) {
	fmt.Fprintln(os.Stderr, err)
	os.Exit(1)
}
