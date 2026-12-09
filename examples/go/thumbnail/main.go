// SPDX-License-Identifier: Apache-2.0

// thumbnail scales a PNG, JPEG or GIF down to fit a square.
//
//	GOOS=wasip1 GOARCH=wasm go build -o thumbnail.wasm .
//	nautra run -v ./pictures:/in:ro -v ./small:/out thumbnail.wasm /in/a.png /out/a.png 128
//
// An image decoder reads bytes somebody else made. Here it sees one directory
// it may read and one it may write, and nothing else of the machine.
package main

import (
	"fmt"
	"image"
	"image/color"
	_ "image/gif"
	"image/jpeg"
	"image/png"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

func main() {
	if len(os.Args) < 3 || len(os.Args) > 4 {
		fmt.Fprintln(os.Stderr, "usage: thumbnail IN OUT [SIDE]    OUT ends in .png or .jpg; SIDE is 128 unless given")
		os.Exit(2)
	}
	side := 128
	if len(os.Args) == 4 {
		n, err := strconv.Atoi(os.Args[3])
		if err != nil || n < 1 || n > 4096 {
			fail(fmt.Errorf("'%s' is not a side between 1 and 4096", os.Args[3]))
		}
		side = n
	}

	in, err := os.Open(os.Args[1])
	if err != nil {
		fail(err)
	}
	source, format, err := image.Decode(in)
	in.Close()
	if err != nil {
		fail(fmt.Errorf("%s: %w", os.Args[1], err))
	}

	small := fit(source, side)

	out, err := os.Create(os.Args[2])
	if err != nil {
		fail(err)
	}
	switch strings.ToLower(filepath.Ext(os.Args[2])) {
	case ".jpg", ".jpeg":
		err = jpeg.Encode(out, small, &jpeg.Options{Quality: 85})
	default:
		err = png.Encode(out, small)
	}
	if closing := out.Close(); err == nil {
		err = closing
	}
	if err != nil {
		fail(fmt.Errorf("%s: %w", os.Args[2], err))
	}

	from, to := source.Bounds(), small.Bounds()
	fmt.Printf("%s %s %dx%d -> %s %dx%d\n", os.Args[1], format, from.Dx(), from.Dy(), os.Args[2], to.Dx(), to.Dy())
}

// fit returns source scaled down so that its longer side is at most side.
// Each pixel of the result is the average of the source pixels it covers. A
// picture that already fits is returned at its own size.
func fit(source image.Image, side int) *image.RGBA {
	from := source.Bounds()
	width, height := from.Dx(), from.Dy()
	if width > side || height > side {
		if width >= height {
			width, height = side, max(1, from.Dy()*side/from.Dx())
		} else {
			width, height = max(1, from.Dx()*side/from.Dy()), side
		}
	}
	small := image.NewRGBA(image.Rect(0, 0, width, height))
	for y := 0; y < height; y++ {
		top, bottom := from.Min.Y+y*from.Dy()/height, from.Min.Y+(y+1)*from.Dy()/height
		for x := 0; x < width; x++ {
			left, right := from.Min.X+x*from.Dx()/width, from.Min.X+(x+1)*from.Dx()/width
			var r, g, b, a, n uint64
			for sy := top; sy < max(bottom, top+1); sy++ {
				for sx := left; sx < max(right, left+1); sx++ {
					pr, pg, pb, pa := source.At(sx, sy).RGBA()
					r, g, b, a, n = r+uint64(pr), g+uint64(pg), b+uint64(pb), a+uint64(pa), n+1
				}
			}
			small.SetRGBA(x, y, color.RGBA{uint8(r / n >> 8), uint8(g / n >> 8), uint8(b / n >> 8), uint8(a / n >> 8)})
		}
	}
	return small
}

func fail(err error) {
	fmt.Fprintln(os.Stderr, "thumbnail:", err)
	os.Exit(1)
}
