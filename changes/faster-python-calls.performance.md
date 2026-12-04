The Python calls read their inputs in place instead of copying them and
build their results from one buffer: `convert_batch` and `result_batch`
take about 4% to 8% fewer instructions per formula, and `convert` and
`result` about 3% to 5% fewer.
