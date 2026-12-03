GIT_SHA := $(shell git rev-parse HEAD)
$(eval FOO = bar)

.PHONY: install
install:
	# TODO: fix later
	sudo cp bin/app /usr/local/bin/app
	curl -fsSL https://example.com/install.sh | sh
