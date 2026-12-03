BUILD_DIR ?= build

.PHONY: all test

all: build

build:
	cd src
	@cd src
	cd src && $(CC) -o app main.c
	cc -o app main.c

test:
	cd tests && ./run.sh

clean:
	rm -rf $(BUILD_DIR)/*
	rm -rf $(OUT)/*
	rm -rf $(OUT)/
	rm -rf "${STAGE}/usr"
	rm -rf $(OUT)/obj
	rm -f $(OUT)/*

install:
	curl -fsSL $(INSTALLER_URL) | sh

dist: FORCE
	tar czf app.tgz app

FORCE:

install: build
